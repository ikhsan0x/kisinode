// The pages for tokens, unique tokens, shared wallets and proofs, in real browsers.
// Needs `playwright` and a finished build.
// Usage: bun tests/kit.js <kisinode binary> [directory for screenshots] [tokens|shared|proofs|connection]
import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { resolve } from 'node:path';
import { chromium } from 'playwright';
import { setup } from './kit/setup.js';

const [program, screenshots, only] = process.argv.slice(2);
const started = Date.now();
const log = (text) => console.log(`${((Date.now() - started) / 1000).toFixed(1).padStart(5)} s  ${text}`);
const timer = setTimeout(() => {
	console.error('timed out');
	process.exit(1);
}, 900_000);

const browser = await chromium.launch();
const test = await setup(browser, resolve(program), screenshots);
let code = 0;
try {
	log('the network has the contracts');
	for (const part of ['tokens', 'shared', 'proofs', 'connection']) {
		if ((only && only !== part) || !existsSync(`${import.meta.dirname}/kit/${part}.js`)) continue;
		const { default: check } = await import(`./kit/${part}.js`);
		await check(test, log);
		// Nobody of one part belongs to the next one
		for (const context of browser.contexts()) await context.close();
		assert.deepEqual(test.errors, [], part);
	}
} catch (error) {
	console.error(error);
	console.error('page errors:', test.errors);
	code = 1;
}
clearTimeout(timer);
await browser.close();
test.stop();
process.exit(code);
