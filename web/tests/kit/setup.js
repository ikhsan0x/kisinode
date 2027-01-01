// A network with the contracts of kips/kip-16.md to 18, and people with a wallet in a real
// browser each, for the parts of tests/kit.js.
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { serve } from '../../scripts/serve.ts';

export const PASSWORD = 'rahasia sekali';
/** Only a name. Requests to it go to the node of this test. */
const RPC = 'https://rpc.kevincode.space';
const build = (name) => resolve(import.meta.dirname, `../../../contracts/build/${name}.json`);

const freePort = () =>
	new Promise((done) => {
		const server = createServer().listen(0, '127.0.0.1', () => {
			const { port } = server.address();
			server.close(() => done(port));
		});
	});

/** Starts everything. `program` is the node, `screenshots` a folder or nothing. */
export async function setup(browser, program, screenshots) {
	const dir = mkdtempSync(join(tmpdir(), 'kisinode-kit-'));
	const env = { ...process.env, KISINODE_PASSWORD: PASSWORD };
	const cli = (...args) => execFileSync(program, args, { env, cwd: dir, encoding: 'utf8' });
	cli('wallet', 'create', 'rich.kisi');
	cli('init', 'net', '--wallet', 'rich.kisi', '--slot-seconds', '2');
	const genesis = JSON.parse(readFileSync(join(dir, 'net/genesis.json'), 'utf8'));
	const rules = { ...genesis.rules, gas_limit: 60_000_000 };
	const upgrades = [{ slot: 1, contracts: true, extended: true, services: true, rules }];
	writeFileSync(join(dir, 'net/upgrades.json'), JSON.stringify(upgrades));
	const [p2p, listen, rpcPort] = await Promise.all([freePort(), freePort(), freePort()]);
	const args = ['run', 'net', '--wallet', 'rich.kisi', '--p2p', `127.0.0.1:${p2p}`];
	const node = spawn(program, [...args, '--listen', `127.0.0.1:${listen}`, '--rpc', `127.0.0.1:${rpcPort}`], { env, cwd: dir });
	await new Promise((done, fail) => {
		let output = '';
		const read = (data) => /RPC: /.test((output += data)) && done();
		node.stdout.on('data', read);
		node.stderr.on('data', read);
		node.on('exit', () => fail(new Error(output)));
	});
	const api = `http://127.0.0.1:${listen}`;
	const rpc = `http://127.0.0.1:${rpcPort}`;

	/** Deploys a contract, and gives its address as `0x...`. */
	const deploy = (name, ...args) => {
		const printed = cli('contract', 'deploy', 'rich.kisi', build(name), ...args, '--node', api);
		return /0x[0-9a-fA-F]{40}\b/.exec(printed)[0];
	};
	const kit = {
		tokens: deploy('KisiFactory', deploy('KisiToken'), deploy('KisiCollection')),
		wallets: deploy('SharedWalletFactory', deploy('SharedWallet')),
		proofs: deploy('KisiProofs')
	};
	const network = { genesis, upgrades, nodes: [`ws://127.0.0.1:${p2p}`], iceServers: [], rpc: RPC, kit };
	const port = await freePort();
	const stopSite = await serve(port);
	const site = `http://localhost:${port}`;
	const errors = [];

	/** Gives this browser the network of the test. */
	async function prepare(context, name) {
		await context.route('**/network.json', (route) => route.fulfill({ json: network }));
		await context.route(`${RPC}/**`, async (route) => {
			const headers = { 'Access-Control-Allow-Origin': '*', 'Access-Control-Allow-Headers': 'content-type' };
			if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers });
			const body = route.request().postData();
			const answer = await fetch(rpc, { method: 'POST', body, headers: { 'content-type': 'application/json' } });
			return route.fulfill({ body: await answer.text(), contentType: 'application/json', headers });
		});
		context.on('weberror', (error) => errors.push(`${name}: ${error.error()}`));
		context.on('console', (message) => message.type() === 'error' && errors.push(`${name}: ${message.text()}`));
	}

	class Person {
		constructor(name, page) {
			Object.assign(this, { name, page });
		}

		/** With a new wallet that has this many KISI. `wide` is the website for computers. */
		static async create(name, { kisi = '100', wide = false } = {}) {
			const viewport = wide ? { width: 1440, height: 900 } : { width: 390, height: 844 };
			const context = await browser.newContext({ viewport, permissions: ['clipboard-read', 'clipboard-write'] });
			await prepare(context, name);
			const page = await context.newPage();
			page.setDefaultTimeout(20_000);
			const person = new Person(name, page);
			/** What opens the same wallet on another device. */
			person.words = [];
			person.root = wide ? 'desktop' : 'app';
			await page.goto(`${site}/app`);
			await person.button('Create with 24 words').click();
			await page.locator('[data-word]').first().waitFor();
			const words = (person.words = await page.locator('[data-word]').allTextContents());
			await person.button('I wrote them down').click();
			for (let i = 1; i <= 3; i++) {
				await page.getByText(`Question ${i} of 3`).waitFor();
				const title = await page.getByRole('heading').textContent();
				await person.button(words[Number(/\d+/.exec(title)[0]) - 1]).click();
			}
			await page.getByLabel('Password', { exact: true }).fill(PASSWORD);
			await page.getByLabel('Repeat the password').fill(PASSWORD);
			await person.button('Done').click();
			await page.getByTestId('balance').waitFor();
			await page.goto(`${site}/app/receive`);
			person.address = (await page.getByText(/^kisi\w{33}$/).first().textContent().catch(() => null))
				?? /kisi\w{33}/.exec((await page.locator('main').innerText()).replace(/\s+/g, ''))[0];
			if (kisi !== '0') {
				cli('wallet', 'send', 'rich.kisi', person.address, kisi, '--node', api);
				await page.goto(`${site}/app`);
				await page.waitForFunction(
					(kisi) => document.querySelector('[data-testid=balance]')?.textContent.replace(/\s/g, '').startsWith(kisi),
					kisi
				);
			}
			return person;
		}

		/** The same wallet on another device, whose connections `cut` ends and `connect` allows
		 * again. It has no others, as browsers find each other over the same kind of connection. */
		async onOtherDevice(name) {
			const context = await browser.newContext({ viewport: { width: 390, height: 844 } });
			await prepare(context, name);
			const page = await context.newPage();
			page.setDefaultTimeout(20_000);
			const open = new Set();
			let isCut = false;
			await page.routeWebSocket(/.*/, (socket) => {
				if (isCut) return void socket.close();
				open.add(socket);
				socket.connectToServer();
			});
			const other = new Person(name, page);
			Object.assign(other, { root: this.root, address: this.address, words: this.words });
			other.cut = () => {
				isCut = true;
				for (const socket of open) socket.close();
				open.clear();
			};
			other.connect = () => (isCut = false);
			await page.goto(`${site}/app/restore`);
			await page.getByRole('textbox').first().fill(this.words.join(' '));
			await other.button('Continue').click();
			await page.getByLabel('Password', { exact: true }).fill(PASSWORD);
			await page.getByLabel('Repeat the password').fill(PASSWORD);
			await other.button('Done').click();
			await page.getByTestId('balance').waitFor();
			return other;
		}

		button(name) {
			return this.page.getByRole('button', { name, exact: true });
		}

		/** Opens a page such as `shared/new`. */
		async go(path) {
			await this.page.goto(`${site}/${this.root}/${path}`);
			await this.page.getByText('Loading...').waitFor({ state: 'detached' });
		}

		/** Types the password into the open dialog, and presses this button. */
		async sign(button) {
			const dialog = this.page.getByRole('dialog');
			await dialog.getByLabel('Password').fill(PASSWORD);
			await dialog.getByRole('button', { name: button }).click();
		}

		async picture(name) {
			if (screenshots) await this.page.screenshot({ path: join(screenshots, `${name}.png`), fullPage: true });
			const [inner, outer] = await this.page.evaluate(() => [document.documentElement.scrollWidth, innerWidth]);
			assert.ok(inner <= outer, `${name} is wider than the screen`);
		}
	}

	/** Asks the node something, as any tool would. */
	const ask = async (method, ...params) => {
		const body = JSON.stringify({ jsonrpc: '2.0', id: 1, method, params });
		const answer = await fetch(rpc, { method: 'POST', headers: { 'content-type': 'application/json' }, body });
		return (await answer.json()).result;
	};

	function stop() {
		node.removeAllListeners('exit');
		node.kill('SIGKILL');
		stopSite();
		rmSync(dir, { recursive: true, force: true, maxRetries: 5 });
	}
	return { browser, site, network, kit, api, cli, ask, errors, prepare, Person, stop };
}
