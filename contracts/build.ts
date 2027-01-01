/**
 * Compiles the contracts in `src` into `build`, which is committed. With `--check`,
 * only tells whether both still belong together.
 */
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import solc from 'solc';
import { keccak256 } from 'viem';

const root = import.meta.dir;
const names = [
	'Chaos',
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
	KisiNames: system('kisi_names'),
	KisiScheduler: system('kisi_scheduler'),
	KisiVrf: system('kisi_vrf'),
	MultiSend: system('multi_send'),
	WrappedKisi: system('wrapped_kisi')
};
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
		outputSelection: {
			'*': {
				'*': [
					'abi',
					'evm.bytecode.object',
					'evm.deployedBytecode.object',
					'evm.deployedBytecode.immutableReferences'
				]
			}
		}
	}
};
const imported = (path: string) => ({ contents: read(join(root, 'node_modules', path)) });
const output = JSON.parse(solc.compile(JSON.stringify(input), { import: imported }));
const problems = (output.errors ?? []).filter(
	// The test contracts use `selfdestruct` and `tstore` on purpose
	({ errorCode, severity }: { errorCode: string; severity: string }) =>
		severity === 'error' || !['5159', '2394'].includes(errorCode)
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

// CreateX is not compiled here: it is the code that runs on Ethereum, byte for byte
const createx = '0xbd8a7ea8cfca7b4e5f5041d7d4b17bc317c5ce42cfbc42066a00cf26b43eb53f';
if (keccak256(`0x${read(system('createx')).trim()}`) !== createx) {
	console.error(`${system('createx')} is not the code of CreateX`);
	process.exit(1);
}
