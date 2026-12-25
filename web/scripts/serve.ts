/**
 * Serves the finished build and the signaling Worker on this computer, with the
 * same runtime that Cloudflare uses. `wrangler dev` would do it too, but needs
 * Node.js.
 *
 * Usage: bun run local <genesis.json> [address of a node, default ws://localhost:5475]
 */
import { mkdtempSync, rmSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const web = resolve(import.meta.dir, '..');

/** Path of the native program that comes with Wrangler. */
function workerd(): string {
	const wrangler = createRequire(join(web, 'node_modules/wrangler/package.json'));
	const main = createRequire(wrangler.resolve('workerd'));
	const platform = `@cloudflare/workerd-${process.platform}-${process.arch === 'x64' ? '64' : 'arm64'}`;
	return main.resolve(`${platform}/bin/workerd`);
}

const text = (value: string) => JSON.stringify(value);

const settings = (port: number, date: string, rpc: string) => `
using Workerd = import "/workerd/workerd.capnp";
const config :Workerd.Config = (
  services = [
    (name = "main", worker = .main),
    (name = "files", disk = (path = ${text(join(web, 'build'))})),
    (name = "internet", network = (allow = ["public", "local"])),
  ],
  sockets = [(name = "http", address = "127.0.0.1:${port}", http = (), service = "main")],
);
const main :Workerd.Worker = (
  modules = [(name = "worker", esModule = embed "local.js")],
  compatibilityDate = ${text(date)},
  bindings = [
    (name = "ROOMS", durableObjectNamespace = "Room"),
    (name = "FILES", service = "files"),
    (name = "RPC_URL", text = ${text(rpc)}),
  ],
  durableObjectNamespaces = [(className = "Room", uniqueKey = "rooms", enableSql = true)],
  durableObjectStorage = (inMemory = void),
  globalOutbound = "internet",
);
`;

/** Resolves once the site answers. The result stops it. `rpc` is the address of a node that
 * knows checkpoints. */
export async function serve(port: number, rpc = ''): Promise<() => void> {
	const dir = mkdtempSync(join(tmpdir(), 'kisinode-site-'));
	const built = await Bun.build({
		entrypoints: [join(web, 'worker/local.ts')],
		outdir: dir,
		external: ['cloudflare:workers']
	});
	if (!built.success) throw new AggregateError(built.logs, 'the Worker does not build');
	const { compatibility_date: date } = Bun.JSONC.parse(
		await Bun.file(join(web, 'wrangler.jsonc')).text()
	) as { compatibility_date: string };
	await Bun.write(join(dir, 'config.capnp'), settings(port, date, rpc));

	const site = Bun.spawn([workerd(), 'serve', join(dir, 'config.capnp')], { stdout: 'inherit', stderr: 'inherit' });
	const stop = () => {
		site.kill();
		rmSync(dir, { recursive: true, force: true });
	};
	for (let i = 0; i < 100; i++) {
		if (site.exitCode !== null) break;
		const answers = await fetch(`http://127.0.0.1:${port}/`).then(({ ok }) => ok, () => false);
		if (answers) return stop;
		await Bun.sleep(100);
	}
	stop();
	throw new Error('the site does not start. Has it been built?');
}

if (import.meta.main) {
	const [genesisFile, node = 'ws://localhost:5475'] = process.argv.slice(2);
	if (!genesisFile) {
		console.error('Usage: bun run local <genesis.json> [address of a node]');
		process.exit(1);
	}
	// Only in the build, so that a private network never ends up in the repository
	const genesis = await Bun.file(genesisFile).json();
	const network = { genesis, upgrades: [], nodes: [node], iceServers: [] };
	await Bun.write(join(web, 'build/network.json'), JSON.stringify(network));
	await serve(8787);
	console.log('http://localhost:8787/app');
}
