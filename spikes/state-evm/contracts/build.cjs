// Regenerates Probe.hex. The compiler is not a project dependency, so run:
//   bun install --no-save solc@0.9.0 && bun run build.cjs
const { readFileSync, writeFileSync } = require('node:fs');
const { join } = require('node:path');
const solc = require('solc');

const input = {
	language: 'Solidity',
	sources: { 'Probe.sol': { content: readFileSync(join(__dirname, 'Probe.sol'), 'utf8') } },
	settings: {
		evmVersion: 'osaka',
		optimizer: { enabled: true, runs: 200 },
		// Keep comments and file paths from changing the bytecode
		metadata: { bytecodeHash: 'none', appendCBOR: false },
		outputSelection: { '*': { '*': ['evm.bytecode.object', 'evm.methodIdentifiers'] } }
	}
};
const output = JSON.parse(solc.compile(JSON.stringify(input)));
for (const error of output.errors ?? []) console.error(error.formattedMessage);
const { bytecode, methodIdentifiers } = output.contracts['Probe.sol'].Probe.evm;
writeFileSync(join(__dirname, 'Probe.hex'), bytecode.object + '\n');
console.log(methodIdentifiers);
