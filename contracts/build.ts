/**
 * Compiles the contracts in `src` into `build`, which is committed. With `--check`,
 * only tells whether both still belong together.
 */
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import solc from 'solc';
import newSolc from 'solc-0.9';
import { keccak256 } from 'viem';

const root = import.meta.dir;
const names = [
	'Chaos',
	'KisiBox',
	'KisiNames',
	'KisiScheduler',
	'KisiVrf',
	'Lottery',
	'MultiSend',
	'Probe',
	'Subscription',
	'Token',
	'VrfLottery',
	'WrappedKisi'
];
/** Only used by others. */
const libraries = ['KisiRandom', 'KisiVrfConsumer'];
/** Installed by the network itself, so `core` holds their final code. */
const system = (file: string) => join(root, '../core/src/system', `${file}.hex`);
const builtIn = {
	KisiNames: system('kisi_names_2'),
	KisiScheduler: system('kisi_scheduler'),
	KisiVrf: system('kisi_vrf_2'),
	MultiSend: system('multi_send'),
	WrappedKisi: system('wrapped_kisi')
};
/** The code that KIP-20 has replaced. Nodes need it for the blocks before. */
const replaced = { KisiNames: system('kisi_names'), KisiVrf: system('kisi_vrf') };
/** Newer contracts, with a newer compiler. The network has installed the others with the
 * code of theirs, so that one must stay. */
const kit = ['KisiCollection', 'KisiFactory', 'KisiProofs', 'KisiToken', 'SharedWallet', 'SharedWalletFactory'];
const read = (path: string) => readFileSync(path, 'utf8');

/** Compiles these files of `src`. Any warning is a mistake. */
function compile(compiler: typeof solc, files: string[], settings = {}) {
	const input = {
		language: 'Solidity',
		sources: Object.fromEntries(files.map((file) => [file, { content: read(join(root, 'src', file)) }])),
		settings: {
			// The rules that `core/src/evm.rs` applies
			evmVersion: 'osaka',
			optimizer: { enabled: true, runs: 200 },
			// Keep comments and file paths from changing the bytecode
			metadata: { bytecodeHash: 'none', appendCBOR: false },
			outputSelection: {
				'*': {
					'*': [
						'abi',
						'evm.bytecode.object',
						'evm.deployedBytecode.object',
						'evm.deployedBytecode.immutableReferences'
					]
				}
			},
			...settings
		}
	};
	const find = (path: string) => {
		const own = join(root, 'src', path);
		return { contents: read(existsSync(own) ? own : join(root, 'node_modules', path)) };
	};
	const output = JSON.parse(compiler.compile(JSON.stringify(input), { import: find }));
	const problems = (output.errors ?? []).filter(
		// The test contracts use `selfdestruct` and `tstore` on purpose
		({ errorCode, severity }: { errorCode: string; severity: string }) =>
			severity === 'error' || !['5159', '2394'].includes(errorCode)
	);
	for (const { formattedMessage } of problems) console.error(formattedMessage);
	if (problems.length > 0) process.exit(1);
	return output.contracts;
}
const output = compile(
	solc,
	[...[...names, ...libraries].map((name) => `${name}.sol`), ...Object.keys(replaced).map((name) => `first/${name}.sol`)]
);
const newOutput = compile(
	newSolc,
	kit.map((name) => `kit/${name}.sol`)
);

function keep(path: string, content: string) {
	if (!process.argv.includes('--check')) writeFileSync(path, content);
	else if (read(path) !== content) {
		console.error(`${path} is outdated. Run: bun run build`);
		process.exit(1);
	}
}

for (const name of names) {
	const { abi, evm } = output[`${name}.sol`][name];
	const json = JSON.stringify({ compiler: solc.version(), abi, bytecode: `0x${evm.bytecode.object}` });
	keep(join(root, 'build', `${name}.json`), json + '\n');
	const path = (builtIn as Record<string, string>)[name];
	if (path) {
		// No constructor runs for these, so nothing could fill in an immutable
		if (Object.keys(evm.deployedBytecode.immutableReferences).length > 0) {
			console.error(`${name} has immutables`);
			process.exit(1);
		}
		keep(path, evm.deployedBytecode.object + '\n');
		console.log(name, 'installed', evm.deployedBytecode.object.length / 2, 'bytes', keccak256(`0x${evm.deployedBytecode.object}`));
	}
	console.log(name, evm.bytecode.object.length / 2, 'bytes');
}

for (const [name, path] of Object.entries(replaced)) {
	keep(path, output[`first/${name}.sol`][name].evm.deployedBytecode.object + '\n');
}

for (const name of kit) {
	const { abi, evm } = newOutput[`kit/${name}.sol`][name];
	const json = JSON.stringify({ compiler: newSolc.version(), abi, bytecode: `0x${evm.bytecode.object}` });
	keep(join(root, 'build', `${name}.json`), json + '\n');
	console.log(name, evm.deployedBytecode.object.length / 2, 'bytes');
}

// Only the interfaces, for the website. With the code, they would be ten times larger
const interfaces = Object.fromEntries(kit.map((name) => [name, newOutput[`kit/${name}.sol`][name].abi]));
keep(join(root, 'build', 'kit.json'), JSON.stringify(interfaces) + '\n');

// CreateX is not compiled here: it is the code that runs on Ethereum, byte for byte
const createx = '0xbd8a7ea8cfca7b4e5f5041d7d4b17bc317c5ce42cfbc42066a00cf26b43eb53f';
if (keccak256(`0x${read(system('createx')).trim()}`) !== createx) {
	console.error(`${system('createx')} is not the code of CreateX`);
	process.exit(1);
}
