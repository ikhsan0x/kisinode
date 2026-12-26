/**
 * Compiles the contracts in `src` into `build`, which is committed. With `--check`,
 * only tells whether both still belong together.
 */
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import solc from 'solc';

const root = import.meta.dir;
const names = ['Lottery', 'Probe', 'Token', 'WrappedKisi'];
/** Only used by others. */
const libraries = ['KisiRandom'];
/** Part of every network from the beginning, so `core` holds its final code. */
const builtIn = { WrappedKisi: join(root, '../core/src/system/wrapped_kisi.hex') };
const read = (path: string) => readFileSync(path, 'utf8');

const input = {
	language: 'Solidity',
	sources: Object.fromEntries(
		[...names, ...libraries].map((name) => [`${name}.sol`, { content: read(join(root, 'src', `${name}.sol`)) }])
	),
	settings: {
		// The rules that `core/src/evm.rs` applies
		evmVersion: 'osaka',
		optimizer: { enabled: true, runs: 200 },
		// Keep comments and file paths from changing the bytecode
		metadata: { bytecodeHash: 'none', appendCBOR: false },
		outputSelection: { '*': { '*': ['abi', 'evm.bytecode.object', 'evm.deployedBytecode.object'] } }
	}
};
const imported = (path: string) => ({ contents: read(join(root, 'node_modules', path)) });
const output = JSON.parse(solc.compile(JSON.stringify(input), { import: imported }));
const problems = (output.errors ?? []).filter(
	// The test contract uses `selfdestruct` on purpose
	({ errorCode, severity }: { errorCode: string; severity: string }) =>
		severity === 'error' || errorCode !== '5159'
);
for (const { formattedMessage } of problems) console.error(formattedMessage);
if (problems.length > 0) process.exit(1);

function keep(path: string, content: string) {
	if (!process.argv.includes('--check')) writeFileSync(path, content);
	else if (read(path) !== content) {
		console.error(`${path} is outdated. Run: bun run build`);
		process.exit(1);
	}
}

for (const name of names) {
	const { abi, evm } = output.contracts[`${name}.sol`][name];
	const json = JSON.stringify({ compiler: solc.version(), abi, bytecode: `0x${evm.bytecode.object}` });
	keep(join(root, 'build', `${name}.json`), json + '\n');
	const path = (builtIn as Record<string, string>)[name];
	if (path) keep(path, evm.deployedBytecode.object + '\n');
	console.log(name, evm.bytecode.object.length / 2, 'bytes');
}
