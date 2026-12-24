// Serves the finished build for a network on this computer.
// Usage: npm run local -- <genesis.json> [node address, default ws://localhost:5475]
import { spawn } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';

const [genesisFile, node = 'ws://localhost:5475'] = process.argv.slice(2);
if (!genesisFile) {
	console.error('Usage: npm run local -- <genesis.json> [node address]');
	process.exit(1);
}
const genesis = JSON.parse(readFileSync(genesisFile, 'utf8'));
// Only in the build, so that a private network never ends up in the repository
const network = { genesis, nodes: [node], iceServers: [] };
writeFileSync(new URL('../build/network.json', import.meta.url), JSON.stringify(network));
spawn('npx', ['wrangler', 'dev', '--port', '8787'], {
	cwd: new URL('..', import.meta.url),
	stdio: 'inherit'
}).on('exit', (code) => process.exit(code ?? 1));
