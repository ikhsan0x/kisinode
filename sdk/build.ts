/** Makes one file for browsers, with the compiled keys inside. Needs Rust and
 * wasm-bindgen-cli, like the website. */
import { $ } from 'bun';
import { mkdirSync } from 'node:fs';
import { join } from 'node:path';

const root = import.meta.dir;
const target = 'wasm32-unknown-unknown';
const folder = process.env.CARGO_TARGET_DIR ?? join(root, '../target');

$.cwd(root);
await $`cargo build --locked -p kisi-sdk --target ${target} --profile release-size`;
await $`wasm-bindgen ${join(folder, target, 'release-size/kisi_sdk.wasm')} --target web --remove-name-section --out-dir build`;
const wasm = await Bun.file(join(root, 'build/kisi_sdk_bg.wasm')).bytes();
await Bun.write(join(root, 'build/wasm.js'), `export default '${wasm.toBase64()}';\n`);
await Bun.write(join(root, 'build/wasm.d.ts'), 'declare const wasm: string;\nexport default wasm;\n');

const { success, logs } = await Bun.build({
	entrypoints: [join(root, 'src/index.ts')],
	outdir: join(root, 'dist'),
	naming: 'kisinode.js',
	target: 'browser',
	minify: true
});
if (!success) throw new AggregateError(logs, 'the SDK does not build');
await $`bunx tsc -p tsconfig.types.json`;

// Websites without a bundler can load it from the site of the wallet
const { version } = await Bun.file(join(root, 'package.json')).json();
const site = join(root, '../web/static/sdk', version.replace(/\.\d+$/, ''));
mkdirSync(site, { recursive: true });
await Bun.write(join(site, 'kisinode.js'), Bun.file(join(root, 'dist/kisinode.js')));
console.log('SDK', version, (await Bun.file(join(root, 'dist/kisinode.js')).bytes()).length, 'bytes');
