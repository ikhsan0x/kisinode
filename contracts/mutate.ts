/**
 * Breaks the contracts of `src/kit` in every line, one change at a time, and tells which
 * changes the tests in `core/tests/kit.rs` do not notice. Takes about 10 minutes.
 *
 *   bun mutate.ts [part of a path or line]
 *   bun mutate.ts KisiBox    (src/KisiBox.sol instead, with core/tests/parts/box.rs)
 *
 * These are left, because they only cost gas: clearing an approval or a link that is empty
 * already, forgetting the link of a destroyed token, and one more byte in
 * `AccountSignature` that nobody looks at.
 */
import oldSolc from 'solc';
import newSolc from 'solc-0.9';
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';

const PARTS = 4;
const isBox = (process.argv[5] ?? process.argv[2]) === 'KisiBox';
const solc = isBox ? oldSolc : newSolc;
if (process.argv.length < 4) {
	const build = ['test', '-p', 'kisi-core', '--test', isBox ? 'revised' : 'kit', '--no-run', '--message-format=json'];
	const { stdout } = spawnSync('cargo', build, { encoding: 'utf8', maxBuffer: 1 << 28 });
	const program = /"executable":"([^"]+(?:kit|revised)[^"]*)"/.exec(stdout)![1];
	const dir = mkdtempSync(`${tmpdir()}/kit-`);
	const parts = [...Array(PARTS).keys()].map(
		(part) =>
			new Promise((done) =>
				spawn('bun', [import.meta.path, dir, `${part}`, program, process.argv[2] ?? ''], { stdio: 'inherit' }).on('exit', done)
			)
	);
	await Promise.all(parts);
	process.exit(0);
}
const [dir, part, program, only] = [process.argv[2], +process.argv[3], process.argv[4], process.argv[5]];
const parts = PARTS;
const src = import.meta.dir + '/src/';
const files = isBox ? ['KisiBox.sol', 'KisiVrfConsumer.sol'] : [...readdirSync(src + 'kit').filter((f) => f.endsWith('.sol')).map((f) => 'kit/' + f), ...readdirSync(src + 'kit/lib').map((f) => 'kit/lib/' + f)];
const sources = Object.fromEntries(files.map((f) => [f, readFileSync(src + f, 'utf8')]));
const names = isBox ? ['KisiBox'] : ['KisiCollection', 'KisiFactory', 'KisiProofs', 'KisiToken', 'SharedWallet', 'SharedWalletFactory'];
const pathOf = (name: string) => (isBox ? `${name}.sol` : `kit/${name}.sol`);
const swaps: [RegExp, string][] = [[/>=/g, '>'], [/<=/g, '<'], [/(?<![=<>-]) > /g, ' >= '], [/ < /g, ' <= '], [/==/g, '!='], [/!=/g, '=='], [/&&/g, '||'], [/\|\|/g, '&&'], [/\+=/g, '-='], [/-=/g, '+='], [/\+\+/g, '--'], [/--/g, '++'], [/ \+ /g, ' - '], [/ - /g, ' + '], [/\btrue\b/g, 'false'], [/\bfalse\b/g, 'true'], [/\|= bit/g, '&= bit'], [/&= ~bit/g, '|= bit'], [/ & /g, ' | ']];
const mutants: [string, number, string, string][] = [];
for (const f of files) if (!isBox || f === 'KisiBox.sol') sources[f].split('\n').forEach((line, i) => {
	const code = line.replace(/\/\/.*/, '');
	if (!code.trim() || /^\s*(error|event|import|pragma|mapping|\*|abstract|contract|library|interface|struct|enum)\b/.test(code)) return;
	const add = (next: string) => next !== code && mutants.push([f, i, next, line.trim()]);
	const cond = /^(\s*if \()(.*)(\)( revert.*| return.*| \{| continue.*| _uris.*| delete.*| _mint.*)?)$/.exec(code);
	if (cond) { add(`${cond[1]}false && (${cond[2]})${cond[3]}`); add(`${cond[1]}true || (${cond[2]})${cond[3]}`); }
	for (const [from, to] of swaps) for (const m of code.matchAll(from)) add(code.slice(0, m.index) + to + code.slice(m.index! + m[0].length));
	// Without this statement. Those that make a value would not compile
	if (/^\s+\S.*;\s*$/.test(code) && !/^\s*(return|\}|let|unchecked)\b/.test(code)) add(code.replace(/\S.*$/, '{}'));
	for (const m of code.matchAll(/(?<![\w.])(\d+)(?![\w.])/g)) add(code.slice(0, m.index) + (BigInt(m[1]) + 1n) + code.slice(m.index! + m[1].length));
});
let broken = 0, noticed = 0; const left: string[] = [];
mutants.forEach(([f, i, next, line], n) => {
	if (n % parts !== part || !`${f}: ${line}`.includes(only)) return;
	const lines = sources[f].split('\n'); lines[i] = next;
	const all = { ...sources, [f]: lines.join('\n') };
	const input = { language: 'Solidity', sources: Object.fromEntries(names.map((x) => [pathOf(x), { content: all[pathOf(x)] }])), settings: { evmVersion: 'osaka', optimizer: { enabled: true, runs: 200 }, metadata: { bytecodeHash: 'none', appendCBOR: false }, outputSelection: { '*': { '*': ['evm.bytecode.object'] } } } };
	const out = JSON.parse(solc.compile(JSON.stringify(input), { import: (p: string) => ({ contents: all[p] }) }));
	if ((out.errors ?? []).some((e: any) => e.severity === 'error')) return;
	broken++;
	const at = `${dir}/m${part}`; mkdirSync(at, { recursive: true });
	for (const x of names) writeFileSync(`${at}/${x}.json`, JSON.stringify({ bytecode: '0x' + out.contracts[pathOf(x)][x].evm.bytecode.object }));
	const run = spawnSync(program, isBox ? ['kisi_box', '--test-threads=2', '-q'] : ['--test-threads=1', '-q'], { env: { KIT: at, BOX: at }, timeout: 60_000 });
	if (run.status === 0) left.push(`${f}:${i + 1}: ${line}   =>   ${next.trim()}`); else noticed++;
});
console.log(`part ${part}: ${mutants.length} in all, ${broken} compiled, ${noticed} noticed`); for (const l of left) console.log('UNNOTICED', l);
