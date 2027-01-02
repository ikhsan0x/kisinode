// Runs a whole network on this computer: four validators, the signaling room, and
// real browsers with a wallet each. Needs `playwright` and a finished build.
// Usage: bun tests/browsers.js <kisinode binary> [directory for screenshots] [part, or 2/3 for the second of three shares]
// The parts are in PARTS.
import assert from 'node:assert/strict';
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { chromium } from 'playwright';
import { serve } from '../scripts/serve.ts';
import { choose } from './parts.js';
import { bech32m } from '@scure/base';

const kisinode = resolve(process.argv[2]);
const screenshots = process.argv[3];
/** A compiled contract, like somebody would bring along. */
const PROBE = resolve(import.meta.dirname, '../../contracts/build/Probe.json');
const PASSWORD = 'rahasia sekali';
const env = { ...process.env, KISINODE_PASSWORD: PASSWORD };

const dir = mkdtempSync(join(tmpdir(), 'kisinode-'));
const processes = [];
let stopSite = () => {};
const started = Date.now();
const log = (text) => console.log(`${((Date.now() - started) / 1000).toFixed(1).padStart(5)} s  ${text}`);

function freePort() {
	return new Promise((done) => {
		const server = createServer().listen(0, '127.0.0.1', () => {
			const { port } = server.address();
			server.close(() => done(port));
		});
	});
}

/** Starts a program and waits until it prints `ready`. */
function start(command, args, ready, options = {}) {
	const child = spawn(command, args, { env, detached: true, ...options });
	processes.push(child);
	return new Promise((done, fail) => {
		let output = '';
		const read = (data) => {
			output += data;
			if (ready.test(output)) done(child);
		};
		child.stdout.on('data', read);
		child.stderr.on('data', read);
		child.on('exit', () => fail(new Error(`${command} stopped:\n${output}`)));
		setTimeout(() => fail(new Error(`${command} is not ready:\n${output}`)), 30_000).unref();
	});
}

const cli = (...args) => execFileSync(kisinode, args, { env, cwd: dir, encoding: 'utf8' });

/** A person with their own browser profile. */
class Person {
	constructor(name, page) {
		this.name = name;
		this.page = page;
	}

	static async open(browser, site, name, network, options = {}) {
		const context = await browser.newContext({
			viewport: { width: 390, height: 844 },
			permissions: ['clipboard-read', 'clipboard-write'],
			...options
		});
		const page = await context.newPage();
		page.setDefaultTimeout(20_000);
		page.on('pageerror', (error) => errors.push(`${name}: ${error}`));
		page.on('console', (message) => {
			// One part of the test stops the server
			const expected = message.text().includes('ERR_CONNECTION_REFUSED');
			if (message.type() === 'error' && !expected) errors.push(`${name}: ${message.text()}`);
		});
		await page.route('**/network.json', (route) => route.fulfill({ json: network }));
		await page.goto(`${site}/app`);
		return new Person(name, page);
	}

	button(name) {
		return this.page.getByRole('button', { name, exact: true });
	}

	async picture(name) {
		if (screenshots) await this.page.screenshot({ path: join(screenshots, `${name}.png`) });
	}

	async choosePassword() {
		await this.page.getByLabel('Password', { exact: true }).fill(PASSWORD);
		await this.page.getByLabel('Repeat the password').fill(PASSWORD);
		await this.button('Done').click();
		await this.page.getByTestId('balance').waitFor();
	}

	/** Gives the browser a place for passkeys that says yes to everything. */
	async addAuthenticator(hasPrf) {
		this.cdp ??= await this.page.context().newCDPSession(this.page);
		await this.cdp.send('WebAuthn.enable');
		const { authenticatorId } = await this.cdp.send('WebAuthn.addVirtualAuthenticator', {
			options: {
				protocol: 'ctap2',
				ctap2Version: 'ctap2_1',
				transport: 'internal',
				hasResidentKey: true,
				hasUserVerification: true,
				isUserVerified: true,
				hasPrf
			}
		});
		return () => this.cdp.send('WebAuthn.removeVirtualAuthenticator', { authenticatorId });
	}

	async deleteWallet() {
		await this.open('settings/security');
		await this.button('Delete the wallet from this browser').click();
		const dialog = this.page.getByRole('dialog');
		await dialog.getByRole('textbox').fill('DELETE');
		await dialog.getByRole('button', { name: 'Delete the wallet from this browser' }).click();
		await this.button('Create a wallet with a passkey').waitFor();
	}

	async createWallet() {
		await this.button('Create with 24 words').click();
		await this.page.locator('[data-word]').first().waitFor();
		this.words = await this.page.locator('[data-word]').allTextContents();
		assert.equal(this.words.length, 24);
		await this.picture('words');
		await this.button('I wrote them down').click();
		for (let i = 1; i <= 3; i++) {
			await this.page.getByText(`Question ${i} of 3`).waitFor();
			const title = await this.page.getByRole('heading').textContent();
			const word = this.words[Number(/\d+/.exec(title)[0]) - 1];
			if (i === 1) {
				const wrong = this.page.locator('.options button').filter({ hasNotText: new RegExp(`^\\s*${word}\\s*$`) });
				await wrong.first().click();
				await this.page.getByText('Look at your notes again').waitFor();
			}
			await this.button(word).click();
		}
		await this.picture('password');
		await this.choosePassword();
		await this.readAddress();
	}

	async restoreWallet(words) {
		this.words = words;
		await this.page.getByRole('link', { name: 'I have 24 words' }).click();
		const field = this.page.getByLabel('24 secret words');
		await field.fill([...words.slice(0, 23), 'zzz'].join(' '));
		await this.button('Continue').click();
		await this.page.getByText('Word 24 is not in the list.').waitFor();
		await field.fill(words.join(' '));
		await this.button('Continue').click();
		await this.choosePassword();
		await this.readAddress();
	}

	async readAddress() {
		await this.page.getByRole('button', { name: /^Copy: kisi/ }).click();
		this.address = await this.page.evaluate(() => navigator.clipboard.readText());
		assert.match(this.address, /^kisi[1-9A-HJ-NP-Za-km-z]{33}$/);
	}

	async home() {
		await this.page.goto(`${new URL(this.page.url()).origin}/app`);
	}

	async balance(expected) {
		const shown = this.page.getByTestId('balance').getByText(expected, { exact: true });
		await shown.waitFor({ timeout: 30_000 }).catch(async () => {
			const text = await this.page.getByTestId('balance').textContent();
			throw new Error(`${this.name} has ${text}, not ${expected}`);
		});
	}

	async open(path) {
		await this.page.goto(`${new URL(this.page.url()).origin}/app/${path}`);
	}

	/** Opens the words with this password, or with the passkey. */
	async showWords(password) {
		await this.open('settings/phrase');
		if (password) await this.page.getByLabel('Password').fill(password);
		await this.button('Show').click();
		await this.page.locator('[data-word]').first().waitFor();
		assert.deepEqual(await this.page.locator('[data-word]').allTextContents(), this.words);
	}

	/** The page counts down until the transaction is in a block, unless that happens
	 * before anybody can see it. */
	async included() {
		const countdown = this.page.getByTestId('countdown');
		const included = this.page.locator('[data-included=true]');
		await countdown.or(included).first().waitFor();
		const text = await countdown.textContent({ timeout: 100 }).catch(() => null);
		if (text !== null) {
			const seconds = Number(text);
			assert.ok(seconds >= 0 && seconds <= 3, `${seconds} seconds with slots of 2`);
			countdowns++;
			await this.picture('menunggu');
		}
		await included.waitFor();
		assert.equal(await countdown.count(), 0);
	}

	async checkSecurity() {
		const { page } = this;
		await this.showWords(PASSWORD);

		await this.open('settings/security');
		await this.button('Change the password').click();
		const dialog = page.getByRole('dialog');
		await dialog.getByLabel('Current password').fill(PASSWORD);
		await dialog.getByRole('button', { name: 'Continue' }).click();
		await dialog.getByLabel('Password', { exact: true }).fill('a new password');
		await dialog.getByLabel('Repeat the password').fill('a new password');
		await dialog.getByRole('button', { name: 'Save' }).click();
		await page.getByText('The new password is in use').waitFor();
		const download = page.waitForEvent('download');
		await page.getByRole('button', { name: 'Save an encrypted backup' }).click();
		const backup = join(dir, 'backup.kisi');
		await (await download).saveAs(backup);
		// The command line wallet opens the file with the new password. It prints the
		// address, and then fails because there is no node
		const { stdout: shown } = spawnSync(kisinode, ['wallet', 'show', backup, '--node', 'http://127.0.0.1:1'], {
			env: { ...env, KISINODE_PASSWORD: 'a new password' },
			encoding: 'utf8'
		});
		assert.ok(shown.includes(this.address));

		await this.open('settings/contacts');
		await this.button('Add a contact').first().click();
		await dialog.getByLabel('Name').fill('Rina');
		await dialog.getByLabel('Address').fill(this.address.replace(/.$/, (c) => (c === 'q' ? 'p' : 'q')));
		await dialog.getByRole('button', { name: 'Save' }).click();
		await page.getByText('The address is mistyped').waitFor();
		await dialog.getByLabel('Address').fill(this.address);
		await dialog.getByRole('button', { name: 'Save' }).click();
		await page.getByRole('link', { name: /Rina/ }).waitFor();
	}

	/** Looks for content that is wider than the screen, on every page, and for the
	 * tabs, which have to be there everywhere. */
	async checkEveryPage() {
		const { page } = this;
		await this.open('history');
		const id = /id=(\w+)/.exec(await page.locator('a[href*="transaction?id="]').first().getAttribute('href'))[1];
		const pages = PAGES.map((path) => path.replace('ID', id).replace('ADDRESS', this.address));
		await this.checkLayout(pages);
	}

	async checkLayout(pages, prefix = '') {
		const { page } = this;
		for (const [name, change] of [
			['gelap', {}],
			['terang', { theme: 'light', language: 'en', decimal: '.' }]
		]) {
			await page.evaluate((change) => {
				const stored = JSON.parse(localStorage.getItem('kisinode-settings') ?? '{}');
				localStorage.setItem('kisinode-settings', JSON.stringify({ ...stored, ...change }));
			}, change);
			for (const path of pages) {
				await this.open(path);
				await page.locator('main').waitFor();
				await page.waitForTimeout(150);
				const wide = await page.evaluate(() =>
					[...document.querySelectorAll('body *')]
						.filter((element) => !element.closest('.scroller') && element.getBoundingClientRect().right > innerWidth + 1)
						.map((element) => element.outerHTML.slice(0, 120))
				);
				assert.deepEqual(wide, [], path);
				const tabs = await page.locator('nav[aria-label=Kisinode]').boundingBox();
				assert.equal(Math.round(tabs.y + tabs.height), page.viewportSize().height, path);
				const file = path.replace(/\?.*/, '').replaceAll('/', '-') || 'beranda';
				await this.picture([prefix, name, file].filter(Boolean).join('-'));
			}
		}
		await page.evaluate(() => localStorage.removeItem('kisinode-settings'));
		await this.home();
	}

	/** Looks at the transaction that the page shows, and at its block. */
	async checkDetails() {
		const { page } = this;
		await this.open('node');
		await page.getByText(/^\d+ ms$/).first().waitFor();
		await this.open('history');
		await page.getByText('−25.5').click();
		const main = page.locator('main');
		await main.getByText('Signature').waitFor();
		// The first transaction of Ani, so it carries her key
		for (const fact of ['Final', 'Public key', '(number 1 of 1)', 'Tip for the proposer', '3,8']) {
			assert.ok((await main.innerText()).includes(fact), fact);
		}
		await page.getByRole('link', { name: '2', exact: true }).click();
		await main.getByText('Signatures root').waitFor();
		for (const fact of ['3 of 4 validators', 'For the proposer (70%)', 'For the community pool (30%)', '25.5 KISI', 'Slot']) {
			assert.ok((await main.innerText()).includes(fact), fact);
		}
		// Arrows between blocks do not pile up behind the way back
		await page.getByRole('link', { name: 'Previous block' }).click();
		await page.getByRole('heading', { name: 'Block 1' }).waitFor();
		await page.getByRole('link', { name: 'Back' }).click();
		await main.getByText('Signature').waitFor();
	}

	/** What this browser has stored before December 2026 goes on working, and so do links
	 * from that time. */
	async checkOldData() {
		const { page, address } = this;
		await this.open('receive');
		await page.getByRole('button', { name: /^Copy: 0x/ }).click();
		const hex = await page.evaluate(() => navigator.clipboard.readText());
		const old = bech32m.encode('kisi', bech32m.toWords(Buffer.from(hex.slice(2), 'hex')));
		const settings = {
			theme: 'light',
			language: 'id',
			decimal: ',',
			contacts: [{ name: 'Myself', address: old }],
			contracts: []
		};
		await page.evaluate(
			async ([address, settings]) => {
				localStorage.setItem('kisinode-settings', settings);
				const done = (request) =>
					new Promise((resolve, reject) => {
						request.onsuccess = () => resolve(request.result);
						request.onerror = () => reject(request.error);
					});
				const db = await done(indexedDB.open('kisinode'));
				const store = db.transaction('wallet', 'readwrite').objectStore('wallet');
				await done(store.put({ ...(await done(store.get('main'))), address }, 'main'));
				db.close();
			},
			[old, JSON.stringify(settings)]
		);
		await page.goto(`${new URL(page.url()).origin}/app/alamat?a=${old}`);
		await page.locator(`[data-address=${address}]`).waitFor();
		assert.equal(new URL(page.url()).pathname, '/app/address');
		assert.equal(await page.locator('html').getAttribute('lang'), 'en');
		assert.equal(await page.locator('html').getAttribute('data-theme'), 'light');
		await this.open('settings/contacts');
		await page.locator(`a[href$="?to=${address}"]`).getByText('Myself').waitFor();
		// Payments of others would look like own ones if the addresses differed
		await this.open('history');
		await page.getByText('−25.5').waitFor();
	}

	/** Follows the links from the explorer. */
	async checkExplorer(validator) {
		const { page } = this;
		const tile = (label) => page.locator('main a, main li').filter({ hasText: label }).first();
		// 100 from the validator, 25.5 to Budi and 0.5 back, 10 to Citra and 1 to
		// herself
		await page.getByText('5 in 30 min').waitFor();
		assert.match(await tile('Med gas price').innerText(), /1.1 Gwei/);
		await tile('Validator').click();
		await page.getByText('Its turn now').waitFor();
		const text = await page.locator('main').innerText();
		assert.ok(text.includes('More than 2/3 of the votes accept a block'), text);
		const made = [...text.matchAll(/Blocks made\s*(\d+)/g)].map(([, count]) => Number(count));
		assert.equal(made.length, 4);
		assert.equal(made.reduce((sum, count) => sum + count, 0), 5);
		await page.locator(`a[href$='${validator}']`).click();
		await page.locator(`[data-address=${validator}]`).waitFor();
		// Sent 100 and 10, and earned most of the fees
		await page.getByText('100 KISI').waitFor();
		await page.getByRole('link', { name: 'Validator' }).waitFor();
		await this.open('explore');
		const search = page.getByRole('searchbox');
		await search.fill(this.address);
		await search.press('Enter');
		await page.locator(`[data-address=${this.address}]`).waitFor();
		assert.equal(await page.locator('.row .main').count(), 3);
		await this.open('explore');
		await search.fill('kisi1wrong');
		await search.press('Enter');
		await page.getByText('Not found').waitFor();
		await this.home();
	}

	async send(to, amount) {
		const { page } = this;
		await page.getByRole('link', { name: 'Send', exact: true }).click();
		await page.getByLabel('To', { exact: true }).fill(to);
		for (const key of amount) await this.button(key).click();
		await this.picture('send');
		await this.button('Review').click();
		const password = page.getByRole('dialog').getByLabel('Password');
		await password.fill('all wrong');
		await this.button('Send now').click();
		await page.getByText('Wrong password.').waitFor();
		await password.fill(PASSWORD);
		await this.picture('tinjau');
		await this.button('Send now').click();
		await this.included();
		await this.picture('transaction');
	}
}

/** Starts a server in this folder, whose wallet has the same name. */
async function startNode(name, peers) {
	const [api, p2p, rpc] = [await freePort(), await freePort(), await freePort()];
	const addresses = ['--listen', `127.0.0.1:${api}`, '--p2p', `127.0.0.1:${p2p}`];
	addresses.push('--rpc', `127.0.0.1:${rpc}`);
	const args = ['run', name, '--wallet', `${name}.kisi`, ...addresses];
	peers.forEach((peer) => args.push('--peer', peer));
	const child = await start(kisinode, args, /P2P: /, { cwd: dir });
	const stop = () => {
		child.removeAllListeners('exit');
		process.kill(-child.pid);
	};
	const http = (port) => `http://127.0.0.1:${port}`;
	/** With `SIGSTOP`, its connections stay open, but it says and does nothing. */
	const signal = (name) => process.kill(-child.pid, name);
	return { api: http(api), rpc: http(rpc), url: `ws://127.0.0.1:${p2p}`, stop, signal };
}

/** The server knows about new rules, and the browser does not. */
async function checkUpgrade(browser, site, { rules }) {
	cli('init', 'new', '--wallet', 'v0.kisi', '--slot-seconds', '2');
	writeFileSync(join(dir, 'new/upgrades.json'), JSON.stringify([{ slot: 1, rules }]));
	writeFileSync(join(dir, 'new.kisi'), readFileSync(join(dir, 'v0.kisi')));
	const { url } = await startNode('new', []);
	await new Promise((resolve) => setTimeout(resolve, 2_000));
	const genesis = JSON.parse(readFileSync(join(dir, 'new/genesis.json'), 'utf8'));
	const old = { genesis, upgrades: [], nodes: [url], iceServers: [] };
	const eko = await Person.open(browser, site, 'Eko', old);
	await eko.createWallet();
	await eko.page.getByText('The network already uses a new version').waitFor();
	await eko.picture('versi-lama');
	await eko.page.context().close();
}

/** Creates a token and sends some of it, then uses a contract from a file. */
async function checkContracts(browser, site) {
	cli('init', 'evm', '--wallet', 'v0.kisi', '--slot-seconds', '2');
	const upgrades = [{ slot: 1, contracts: true }];
	writeFileSync(join(dir, 'evm/upgrades.json'), JSON.stringify(upgrades));
	writeFileSync(join(dir, 'evm.kisi'), readFileSync(join(dir, 'v0.kisi')));
	const { api, url } = await startNode('evm', []);
	const genesis = JSON.parse(readFileSync(join(dir, 'evm/genesis.json'), 'utf8'));
	const explorer = 'https://kisiscan.kevincode.space';
	const network = { genesis, upgrades, nodes: [url], iceServers: [], explorer };
	const [fani, gita] = await Promise.all(
		['Fani', 'Gita'].map((name) => Person.open(browser, site, name, network))
	);
	/** Addresses of contracts that KisiScan has verified, with their interfaces. */
	const verified = new Map();
	const answer = (route) => {
		const abi = verified.get(new URL(route.request().url()).searchParams.get('address'));
		const json = abi ? { status: '1', result: JSON.stringify(abi) } : { status: '0', result: '' };
		return route.fulfill({ json, headers: { 'Access-Control-Allow-Origin': '*' } });
	};
	for (const person of [fani, gita]) await person.page.route(`${explorer}/**`, answer);
	// Not at the same time, because they share a clipboard
	await fani.createWallet();
	await gita.createWallet();
	cli('wallet', 'send', 'v0.kisi', fani.address, '10', '--node', api);
	await fani.balance('10');
	const { page } = fani;
	const dialog = page.getByRole('dialog');
	const main = page.locator('main');
	const confirm = async (text) => {
		await dialog.getByLabel('Password').fill(PASSWORD);
		await fani.picture('contracts-review');
		await dialog.getByRole('button', { name: text }).click();
		await page.locator('[data-included=true]').waitFor();
	};

	await page.getByRole('link', { name: 'More' }).click();
	await page.getByRole('link', { name: /^Smart contracts/ }).click();
	await fani.picture('contracts');
	await page.getByRole('link', { name: 'Create a token' }).click();
	await page.getByLabel('Name of the token').fill('Kopi Susu');
	await page.getByLabel('Symbol').fill('KOPI');
	await page.getByLabel('Supply').fill('1,000');
	await fani.picture('contracts-token');
	await fani.button('Review').click();
	await confirm('Deploy now');
	await page.getByText('1,000 KOPI').waitFor();
	await fani.picture('contracts-transaction');
	await page.getByRole('link', { name: 'Use this contract' }).click();
	await page.getByRole('heading', { name: 'Kopi Susu' }).waitFor();
	await main.getByText(`1${'0'.repeat(21)}`, { exact: true }).waitFor();
	await page.getByText('balanceOf', { exact: true }).click();
	await page.getByLabel(/^account/).fill(fani.address);
	await main.locator('details[open]').getByRole('button', { name: 'Read' }).click();
	assert.equal(await main.locator('details[open] [role=status]').innerText(), `1${'0'.repeat(21)}`);
	await fani.picture('contracts-use');

	// A payment in the new token, with the address of Gita in the other format
	await fani.home();
	const tokens = 'main a[href*="/app/token?a="]';
	assert.match(await page.locator(tokens).innerText(), /Kopi Susu\s+kisi\w{4}…\w{4}\s+1,000 KOPI/);
	await page.locator(tokens).click();
	await gita.page.getByRole('link', { name: 'Receive' }).click();
	await gita.page.getByRole('button', { name: /^Copy: 0x/ }).click();
	const hex = await gita.page.evaluate(() => navigator.clipboard.readText());
	assert.match(hex, /^0x[0-9a-fA-F]{40}$/);
	await page.getByLabel('To', { exact: true }).fill(hex);
	await page.getByLabel('Amount (KOPI)').fill('5000');
	await fani.button('Review').click();
	await page.getByText('Not enough KOPI.').waitFor();
	await page.getByLabel('Amount (KOPI)').fill('250.5');
	await fani.button('Review').click();
	await dialog.locator(`[data-address=${gita.address}]`).waitFor();
	await confirm('Send now');
	await fani.picture('contracts-send-token');
	// What the token was asked to do, and what the gas was for
	const call = page.getByTestId('call');
	assert.match(
		await call.innerText(),
		/^transfer\(address to, uint256 value\)[^]*to address[^]*value uint256\s+250500000000000000000\s+\(250\.5 KOPI\)/
	);
	assert.match(
		await page.getByTestId('gas').innerText(),
		/Start\s+21,000\s+Size, 2,6\d\d bytes\s+78\d,\d{3}\s+Contract\s+\d\d,\d{3}/
	);
	await fani.button('Raw').click();
	assert.match(await call.innerText(), /0xa9059cbb\s+\[0\]\s+0{24}[0-9a-f]{40}\s+\[1\]\s+[0-9a-f]{64}\s+68 bytes/);
	await fani.open('explore/transactions');
	await main.getByText('250.5 KOPI').first().waitFor();
	await fani.open('history');
	await main.getByText('Kopi Susu').first().waitFor();
	await gita.home();
	await gita.page.locator(tokens).waitFor();
	assert.match(await gita.page.locator('main').innerText(), /Your tokens[^]*250\.5 KOPI[^]*\+250\.5 KOPI/);
	await gita.picture('contracts-home');

	await fani.open('contracts/deploy');
	await page.getByLabel('File of the contract').setInputFiles(PROBE);
	await fani.picture('contracts-deploy');
	await fani.button('Review').click();
	await confirm('Deploy now');
	await page.getByRole('link', { name: 'Use this contract' }).click();
	await page.getByRole('heading', { name: 'Probe' }).waitFor();
	const use = async (name, ...values) => {
		const item = main.locator('details').filter({ has: page.getByText(name, { exact: true }) });
		await item.locator('summary').click();
		const fields = item.locator('input');
		for (const [i, value] of values.entries()) await fields.nth(i).fill(value);
		await item.getByRole('button').click();
		return item;
	};
	const deposit = await use('deposit', '0.5');
	await dialog.getByText('The contract refuses: send exactly 1 KISI').waitFor();
	await fani.picture('contracts-refuse');
	await page.keyboard.press('Escape');
	await deposit.locator('input').fill('1');
	await deposit.getByRole('button').click();
	await confirm('Run');
	await page.goBack();
	// 0.001 for each of five transactions at most
	const read = await use('deposits', fani.address);
	await read.getByText(`1${'0'.repeat(18)}`).waitFor();
	await use('fail', '3');
	await dialog.getByText('The contract refuses: TooLow(wanted: 5, given: 3)').waitFor();
	await page.keyboard.press('Escape');
	// Has no values to fill in, so the answer is already there
	await main.getByText(/chain: 5474/).waitFor();
	const store = await use('store', '7', 'x');
	await store.getByText('One of the values does not fit').waitFor();
	await store.locator('input').nth(1).fill('42');
	await store.getByRole('button').click();
	await confirm('Run');
	await main.getByText('Stored', { exact: true }).waitFor();
	assert.match(await main.innerText(), /store[^]*Event[^]*key 7[^]*value 42/);
	await fani.picture('contracts-event');
	const id = new URL(page.url()).searchParams.get('id');
	await fani.open('contracts');
	const link = page.getByRole('link', { name: /^Probe/ });
	const probe = new URL(await link.getAttribute('href'), page.url()).searchParams.get('a');
	const token = page.getByRole('link', { name: /^Kopi Susu/ });
	const kopi = new URL(await token.getAttribute('href'), page.url()).searchParams.get('a');

	// Gita has no interface of this contract, but KisiScan knows its source code. The link
	// is one from there, with a function that is filled in already
	verified.set(probe, JSON.parse(readFileSync(PROBE, 'utf8')).abi);
	const guest = gita.page;
	await gita.open(`contracts/use?a=${probe}&f=0x6ed28ed0&v=${encodeURIComponent('["7", "43"]')}`);
	await guest.getByText('KisiScan has verified the source code').waitFor();
	const opened = guest.locator('details[open]');
	await opened.getByText('store', { exact: true }).waitFor();
	assert.deepEqual(await opened.locator('input').evaluateAll((all) => all.map(({ value }) => value)), ['7', '43']);
	await gita.picture('contracts-from-kisiscan');
	await gita.open(`transaction?id=${id}`);
	await guest.getByText('which KisiScan has verified').waitFor();
	const more = guest.getByRole('link', { name: 'View on KisiScan' });
	assert.equal(await more.getAttribute('href'), `${explorer}/tx/${id}`);

	const pages = ['contracts/token', 'contracts/deploy', '', 'history', 'explore', 'explore/transactions', `transaction?id=${id}`, `address?a=${kopi}`];
	await fani.checkLayout([...pages, `contracts/use?a=${probe}`, `token?a=${kopi}`, 'contracts'], 'contracts');
	await Promise.all([fani, gita].map((person) => person.page.context().close()));
}

/** Delegates to two validators, earns something, and takes a part back. A period only
 * takes 8 seconds. */
/** Devices that lack too many blocks start with the newest state instead. */
async function checkSnapshot(browser) {
	cli('init', 'snap', '--wallet', 'v0.kisi', '--slot-seconds', '1');
	// A snapshot every twelve seconds, and never enough stake to elect anybody
	const staking = {
		period_slots: 2,
		max_validators: 4,
		min_stake: '1',
		unbonding_periods: 1_000,
		min_total_stake: '900000000',
		min_validators: 4,
		faucet: null
	};
	const upgrades = [{ slot: 1, staking }];
	writeFileSync(join(dir, 'snap/upgrades.json'), JSON.stringify(upgrades));
	writeFileSync(join(dir, 'snap.kisi'), readFileSync(join(dir, 'v0.kisi')));
	const { api, url } = await startNode('snap', []);
	const port = await freePort();
	const stop = await serve(port, `${api}/rpc`);
	try {
		const genesis = JSON.parse(readFileSync(join(dir, 'snap/genesis.json'), 'utf8'));
		const explorer = 'https://kisiscan.example.com';
		const network = { genesis, upgrades, nodes: [url], iceServers: [], explorer, mostMissing: 3 };
		const site = `http://localhost:${port}`;
		const pay = (to, amount) => cli('wallet', 'send', 'v0.kisi', to, amount, '--node', api);
		const ask = async (method) => {
			const body = JSON.stringify({ jsonrpc: '2.0', id: 1, method, params: [] });
			const headers = { 'Content-Type': 'application/json' };
			return (await (await fetch(`${api}/rpc`, { method: 'POST', headers, body })).json()).result;
		};
		const known = async () => Number((await ask('kisi_getCheckpoint'))?.height ?? 0);
		const other = /kisi\w{33}/.exec(cli('wallet', 'create', 'other.kisi'))[0];
		/** Until there is a snapshot that a device with `height` blocks would take. */
		const grow = async (height) => {
			while ((await known()) <= height + 3) pay(other, '1');
		};

		/** Lets the server wait until the page knows the checkpoint. Else it could have these
		 * few blocks before that, and would not need a snapshot. Counts from the next page on. */
		const hold = async ({ page }) => {
			const checkpoint = page.waitForResponse((response) => response.url().includes('/api/checkpoint'));
			await page.routeWebSocket(
				({ href }) => href.startsWith(url),
				async (socket) => {
					try {
						await (await checkpoint).finished();
						await new Promise((resolve) => setTimeout(resolve, 200));
						socket.connectToServer();
					} catch {
						// The page was closed meanwhile, and must not hide what the test has to say
					}
				}
			);
		};

		// A device that was there from the beginning
		const lama = await Person.open(browser, site, 'Lama', network);
		await lama.createWallet();
		pay(lama.address, '7');
		await lama.balance('7');
		await lama.open('history');
		await lama.page.getByText('+7 KISI').waitFor();
		assert.equal(await lama.page.getByText('Older transactions are not on this device').count(), 0);
		const before = Number(await ask('eth_blockNumber'));
		await lama.page.goto('about:blank');

		pay(lama.address, '5');
		await grow(before);
		const base = await known();
		pay(other, '1');

		// A new one gets everything from the server, but only a few blocks
		const baru = await Person.open(browser, site, 'Baru', network);
		await hold(baru);
		await baru.page.reload();
		await baru.createWallet();
		await baru.page.getByText('1 connected').waitFor();
		pay(baru.address, '3');
		await baru.balance('3');
		await baru.open('explore/blocks');
		const heights = async (person) => {
			await person.page.locator('main a[href*="/app/block?n="]').first().waitFor();
			const links = person.page.locator('main a[href*="/app/block?n="]');
			const numbers = await links.evaluateAll((all) => all.map(({ search }) => Number(/\d+/.exec(search))));
			return Math.min(...numbers);
		};
		assert.ok((await heights(baru)) > base);
		await baru.open('history');
		await baru.page.getByText('+3 KISI').waitFor();
		await baru.page.getByText('Older transactions are not on this device').waitFor();
		const more = baru.page.getByRole('link', { name: 'View on KisiScan' });
		assert.equal(await more.getAttribute('href'), `${explorer}/address/${baru.address}`);
		await baru.picture('history-from-snapshot');
		// Sends, which needs the right state, also after a restart
		await baru.home();
		await baru.send(other, '1');
		await baru.home();
		await baru.balance('1.9987');

		// The old one skips what it has missed, and still knows what it had before
		await hold(lama);
		await lama.page.goto(`${site}/app`);
		await lama.balance('12');
		await lama.open('explore/blocks');
		assert.ok((await heights(lama)) > before + 1);
		await lama.open('history');
		await lama.page.getByText('+7 KISI').waitFor();
		await lama.page.getByText('Older transactions are not on this device').waitFor();
		await lama.home();
		await lama.send(baru.address, '2');
		await baru.balance('3.9987');
		await Promise.all([lama, baru].map((person) => person.page.context().close()));
	} finally {
		stop();
	}
}

async function checkStakes(browser, site) {
	cli('init', 'stake', '--wallet', 'v0.kisi', '--slot-seconds', '1');
	const staking = {
		period_slots: 8,
		max_validators: 4,
		min_stake: '100',
		unbonding_periods: 1,
		min_total_stake: '1000',
		min_validators: 2,
		faucet: null
	};
	const upgrades = [{ slot: 3, staking }];
	const json = readFileSync(join(dir, 'stake/genesis.json'), 'utf8');
	writeFileSync(join(dir, 'stake.kisi'), readFileSync(join(dir, 'v0.kisi')));
	const operator = /kisi\w{33}/.exec(cli('wallet', 'create', 'stake2.kisi'))[0];
	mkdirSync(join(dir, 'stake2'));
	writeFileSync(join(dir, 'stake2/genesis.json'), json);
	for (const name of ['stake', 'stake2']) {
		writeFileSync(join(dir, name, 'upgrades.json'), JSON.stringify(upgrades));
	}
	const { api, url } = await startNode('stake', []);
	await startNode('stake2', [url]);
	const network = {
		genesis: JSON.parse(json),
		upgrades,
		nodes: [url],
		iceServers: [],
		faucet: 'https://faucet.example.com'
	};
	const hana = await Person.open(browser, site, 'Hana', network);
	const { page } = hana;
	await hana.createWallet();
	const free = page.getByRole('link', { name: 'Get free KISI' });
	assert.equal(await free.getAttribute('href'), `https://faucet.example.com?a=${hana.address}&l=en`);
	await hana.picture('stake-kosong');
	const pay = (to, amount) => cli('wallet', 'send', 'v0.kisi', to, amount, '--node', api);
	pay(operator, '1000');
	pay(hana.address, '5000');
	cli('stake', 'register', 'stake2.kisi', '100', '--commission', '10', '--node', api);
	await hana.balance('5,000');

	const dialog = page.getByRole('dialog');
	const main = page.locator('main');
	const confirm = async (text) => {
		await dialog.getByLabel('Password').fill(PASSWORD);
		await dialog.getByRole('button', { name: text, exact: true }).click();
		await page.locator('[data-included=true]').waitFor();
	};
	await page.getByRole('link', { name: /Delegate KISI and/ }).click();
	await page.getByText('Rewards start once at least 4 validators').waitFor();
	await hana.picture('stake-awal');
	await page.getByRole('link', { name: 'Delegate', exact: true }).click();
	const amount = page.getByLabel('Amount', { exact: true });
	await amount.fill('1');
	await page.getByText('Every validator has to get at least 1 KISI.').waitFor();
	await amount.fill('9000');
	await page.getByText(/^At most 4,999\.\d+ KISI/).waitFor();
	assert.ok(await hana.button('Review').isDisabled());
	await amount.fill('3000.5');
	assert.equal(await main.getByText('1,500.25').count(), 2);
	await hana.picture('stake-delegate');
	await hana.button('Review').click();
	await dialog.getByText('2 validators, in equal parts').waitFor();
	await hana.picture('stake-tinjau');
	await confirm('Delegate now');
	assert.match(await main.innerText(), /Delegate stake\s+3,000\.5 KISI/);
	await hana.picture('stake-transaction');
	const id = new URL(page.url()).searchParams.get('id');

	// Everybody checks in, the validators are elected, and the first rewards come
	await hana.home();
	await hana.balance(/^1,999\.498\d$/);
	await page.getByRole('link', { name: /^Stake/ }).click();
	await page.getByText(/^About .* KISI per day right now$/).waitFor({ timeout: 40_000 });
	await page.waitForFunction(() => {
		const text = document.querySelector('[data-testid=delegated]').textContent;
		return Number(text.replace(/[^\d.]/g, '')) > 3001;
	}, null, { timeout: 40_000 });
	await hana.picture('stake-reward');

	// A part comes back after the next period
	assert.match(await main.innerText(), /APR\s+[\d,]+%[^]*Next reward/);
	await main.getByText('What the APR means').click();
	await main.getByText(/^Now, with [\d,]+ KISI$/).waitFor();
	await hana.picture('stake-apr');
	await main.getByRole('button', { name: /^Withdraw from/ }).first().click();
	await dialog.getByLabel(/^Amount/).fill('200');
	await hana.picture('stake-withdraw');
	await confirm('Withdraw');
	await page.getByText('Withdraw stake').first().waitFor();
	await hana.open('stake');
	await page.getByText('On the way back').waitFor();
	await hana.picture('stake-waiting');
	await hana.button('Claim 200 KISI').click({ timeout: 40_000 });
	await confirm('Claim now');
	assert.match(await main.innerText(), /Claim stake\s+200 KISI/);
	await hana.home();
	await hana.balance(/^2,199\.49\d+$/);

	await hana.open('validator');
	await page.getByText('More than 2/3 of the votes accept a block').waitFor();
	assert.match(await main.innerText(), /Votes\s+\d+(\.\d+)?%[^]*Commission\s+(0|10)%/);
	// A check-in is free, so it pays less than the base fee
	await hana.open('explore/transactions');
	const rows = main.locator('.row').filter({ hasText: 'Validator check-in' });
	await rows.first().locator('a[href*="transaction?id="]').click();
	await page.waitForURL('**/transaction?id=*');
	await main.getByText('Highest gas price').waitFor();
	const checkIn = new URL(page.url()).searchParams.get('id');
	await hana.checkLayout(['stake', 'stake/delegate', 'validator', 'history', 'explore/transactions', `transaction?id=${id}`, `transaction?id=${checkIn}`, `address?a=${operator}`, ''], 'stake');
	await page.context().close();
}

/** A wallet that lives in a passkey, and one that is only locked with it. */
async function checkPasskeys(browser, site, network, pay) {
	const citra = await Person.open(browser, site, 'Citra', network);
	const { page } = citra;
	const dialog = page.getByRole('dialog');
	const removeOld = await citra.addAuthenticator(false);
	await citra.button('Create a wallet with a passkey').click();
	await page.getByText('Whatever keeps this passkey does not support wallets yet').waitFor();
	await removeOld();

	await citra.addAuthenticator(true);
	await citra.picture('welcome-passkey');
	await citra.button('Create a wallet with a passkey').click();
	await page.getByTestId('balance').waitFor();
	await page.getByText('Write down your 24 words too').waitFor();
	await citra.picture('beranda-passkey');
	await citra.readAddress();
	const { address } = citra;
	pay(address, '10');
	await citra.balance('10');

	// Sending needs no password
	await page.getByRole('link', { name: 'Send', exact: true }).click();
	await page.getByLabel('To', { exact: true }).fill(address);
	await citra.button('1').click();
	await citra.button('Review').click();
	assert.equal(await dialog.getByLabel('Password').count(), 0);
	await citra.button('Send now').click();
	await citra.included();

	await citra.open('settings/phrase');
	await citra.button('Show').click();
	await page.locator('[data-word]').first().waitFor();
	const words = await page.locator('[data-word]').allTextContents();
	await citra.home();
	await page.getByTestId('balance').waitFor();
	assert.equal(await page.getByText('Write down your 24 words too').count(), 0);

	// As on a new device that has the same passkeys
	await citra.deleteWallet();
	await citra.button('Sign in with a passkey').click();
	await citra.balance('9.9987');
	await citra.readAddress();
	assert.equal(citra.address, address);

	// A backup file and the way back need a password
	await citra.open('settings/security');
	await page.getByText('The wallet is also kept where your passkeys are').waitFor();
	await citra.picture('keamanan-passkey');
	await page.getByRole('button', { name: 'Save an encrypted backup' }).click();
	await dialog.getByLabel('Password', { exact: true }).fill('for the file');
	await dialog.getByLabel('Repeat the password').fill('for the file');
	const download = page.waitForEvent('download');
	await dialog.getByRole('button', { name: 'Save' }).click();
	const backup = join(dir, 'passkey.kisi');
	await (await download).saveAs(backup);
	const { stdout: shown } = spawnSync(kisinode, ['wallet', 'show', backup, '--node', 'http://127.0.0.1:1'], {
		env: { ...env, KISINODE_PASSWORD: 'for the file' },
		encoding: 'utf8'
	});
	assert.ok(shown.includes(address));
	await page.getByRole('button', { name: 'Go back to a password' }).click();
	await dialog.getByLabel('Password', { exact: true }).fill(PASSWORD);
	await dialog.getByLabel('Repeat the password').fill(PASSWORD);
	await dialog.getByRole('button', { name: 'Save' }).click();
	await page.getByText('The new password is in use').waitFor();
	citra.words = words;
	await citra.showWords(PASSWORD);
	await page.context().close();

	// These words are older than the passkey, so it can only open them here
	const dewi = await Person.open(browser, site, 'Dewi', network);
	await dewi.addAuthenticator(true);
	await dewi.createWallet();
	await dewi.open('settings/security');
	const use = dewi.page.getByRole('button', { name: /^Use a passkey/ });
	await use.click();
	const question = dewi.page.getByRole('dialog');
	await question.getByLabel('Current password').fill('not this one');
	await question.getByRole('button', { name: 'Continue' }).click();
	await question.getByText('Wrong password.').waitFor();
	await question.getByLabel('Current password').fill(PASSWORD);
	await question.getByRole('button', { name: 'Continue' }).click();
	await question.getByRole('button', { name: 'Create the passkey' }).click();
	await dewi.page.getByText('Only opens the wallet in this browser').waitFor();
	await dewi.showWords();
	await dewi.deleteWallet();
	await dewi.button('Sign in with a passkey').click();
	await dewi.page.getByText('This passkey only opens the wallet on the device where it was made').waitFor();
	await dewi.page.context().close();
}

/** What the landing page gets from the public RPC, without asking it. */
function answerRpc({ id, method, params }) {
	const word = (n) => BigInt(n).toString(16).padStart(64, '0');
	const text = (t) => word(32) + word(t.length) + Buffer.from(t).toString('hex').padEnd(64, '0');
	const tokens = { '0x06fdde03': text('Kopi'), '0x95d89b41': text('KOPI'), '0x18160ddd': word(5n * 10n ** 18n) };
	const result = {
		eth_blockNumber: () => '0x30',
		eth_getBlockByNumber: () => ({ timestamp: `0x${Math.floor(Date.now() / 1000 - 300).toString(16)}` }),
		eth_call: () => `0x${tokens[params[0].data]}`
	}[method]();
	return { jsonrpc: '2.0', id, result };
}

/** The tutorial for a validator on a server, linked from the landing page. */
async function checkGuide(browser, site) {
	const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, permissions: ['clipboard-read', 'clipboard-write'] });
	const page = await context.newPage();
	page.setDefaultTimeout(20_000);
	page.on('pageerror', (error) => errors.push(`tutorial: ${error}`));
	page.on('console', (message) => message.type() === 'error' && errors.push(`tutorial: ${message.text()}`));
	const fits = async (what) => {
		for (const width of [320, 390, 1280]) {
			await page.setViewportSize({ width, height: 800 });
			const wide = await page.evaluate(() => document.documentElement.scrollWidth);
			assert.ok(wide <= width, `${what} is ${wide} wide on a screen of ${width}`);
		}
	};
	await page.goto(site);
	await page.getByRole('link', { name: 'Run a validator on your own server' }).click();
	await page.getByRole('heading', { level: 1, name: 'Run a validator on a server' }).waitFor();
	await fits('the tutorial');
	const install = 'curl -fsSL https://kisinode.kevincode.space/install.sh | sudo sh';
	await page.getByRole('button', { name: `Copy: ${install}`, exact: true }).first().click();
	await page.getByRole('button', { name: `Copied: ${install}`, exact: true }).waitFor();
	assert.equal(await page.evaluate(() => navigator.clipboard.readText()), install);
	await page.getByRole('link', { name: 'Bahasa Indonesia' }).click();
	await page.waitForURL('**/id/run-validator*');
	await page.getByRole('heading', { level: 1, name: 'Jalankan validator di server' }).waitFor();
	assert.equal(await page.locator('html').getAttribute('lang'), 'id');
	await fits('the Indonesian tutorial');
	await context.close();
}

/** The documentation: menu, search, both languages, and nothing too wide on any page. */
async function checkDocs(browser, site) {
	const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, permissions: ['clipboard-read', 'clipboard-write'] });
	const page = await context.newPage();
	page.setDefaultTimeout(20_000);
	page.on('pageerror', (error) => errors.push(`documentation: ${error}`));
	page.on('console', (message) => message.type() === 'error' && errors.push(`documentation: ${message.text()}`));
	const heading = (name) => page.getByRole('heading', { level: 1, name, exact: true }).waitFor();
	const menu = () => page.locator('aside').getByRole('navigation', { name: 'Documentation' });

	await page.goto(`${site}/docs`);
	await heading('What Kisinode is');
	await menu().getByRole('link', { name: 'Start with a wallet' }).click();
	await page.waitForURL('**/docs/wallet');
	await heading('Start with a wallet');
	assert.equal(await menu().locator('[aria-current=page]').textContent(), 'Start with a wallet');
	await page.getByRole('navigation', { name: 'On this page' }).getByRole('link', { name: 'Keep a backup' }).click();
	await page.waitForURL('**/docs/wallet#keep-a-backup');
	await page.getByRole('link', { name: 'Next Get, send and receive KISI' }).click();
	await heading('Get, send and receive KISI');

	// Only now is the index loaded. The keyboard is enough to get to a result
	const loaded = () => page.evaluate(() => performance.getEntriesByType('resource').some(({ name }) => name.endsWith('search.json')));
	assert.equal(await loaded(), false);
	await page.keyboard.press('/');
	const field = page.getByRole('combobox', { name: 'Search the documentation' });
	await field.fill('PÉNALTY');
	await page.getByRole('option').filter({ hasText: 'The 5% penalty' }).first().waitFor();
	assert.equal(await loaded(), true);
	await page.keyboard.press('ArrowDown');
	await page.keyboard.press('ArrowUp');
	const first = await page.getByRole('option', { selected: true }).getAttribute('href');
	await page.keyboard.press('Enter');
	await page.waitForURL(`${site}${first}`);
	assert.equal(await page.getByRole('dialog').count(), 0);
	await page.keyboard.press('Control+k');
	await field.fill('qqqzzz');
	await page.getByText('Nothing found.').waitFor();
	await page.keyboard.press('Escape');

	// A technical page and a KIP, with their links between the files
	await menu().getByRole('link', { name: 'Consensus' }).click();
	await heading('Consensus');
	await menu().getByText('Proposals (KIPs)').click();
	await menu().getByRole('link', { name: 'KIP-12: Scheduled calls' }).click();
	await heading('KIP-12: Scheduled calls');
	await page.locator('article dl').getByRole('link', { name: 'KIP-10' }).click();
	await page.waitForURL('**/docs/kips/kip-10');

	// The other language stays on the same page
	await page.goto(`${site}/docs/staking`);
	await page.getByRole('link', { name: 'Bahasa Indonesia' }).click();
	await page.waitForURL('**/id/docs/staking');
	await heading('Titipkan stake');
	assert.equal(await page.locator('html').getAttribute('lang'), 'id');
	await page.getByRole('button', { name: 'Cari' }).click();
	await page.getByRole('combobox').fill('denda');
	await page.getByRole('option').filter({ hasText: 'Denda 5%' }).first().click();
	await page.waitForURL('**/id/docs/staking#denda-5');
	await page.goto(`${site}/id/docs/spec/consensus`);
	await page.getByText('Halaman ini hanya tersedia dalam bahasa Inggris.').waitFor();
	await page.getByRole('link', { name: 'English' }).click();
	await page.waitForURL('**/docs/spec/consensus');

	await page.goto(`${site}/docs/node`);
	await page.getByRole('button', { name: 'Copy', exact: true }).first().click();
	await page.getByRole('button', { name: 'Copied', exact: true }).waitFor();
	assert.equal(await page.evaluate(() => navigator.clipboard.readText()), 'cargo install --path node');

	// On a phone the menu opens from the header
	await page.setViewportSize({ width: 390, height: 800 });
	await page.locator('header').getByLabel('Menu').click();
	await page.locator('header').getByRole('link', { name: 'Names that end in .kisi' }).click();
	await heading('Names that end in .kisi');
	assert.equal(await page.locator('header details[open]').count(), 0);

	await page.setViewportSize({ width: 1280, height: 800 });
	const paths = await menu().locator('a[href^="/docs"]').evaluateAll((links) => links.map((a) => a.getAttribute('href')));
	assert.ok(paths.length > 30, `${paths.length} pages`);
	for (const path of paths.flatMap((path) => [path, `/id${path}`])) {
		await page.goto(`${site}${path}`);
		for (const width of [320, 390, 1280]) {
			await page.setViewportSize({ width, height: 800 });
			const wide = await page.evaluate(() => document.documentElement.scrollWidth);
			assert.ok(wide <= width, `${path} is ${wide} wide on a screen of ${width}`);
			const cut = await page.evaluate(() =>
				[...document.querySelectorAll('header a, header button, header summary')]
					.filter((e) => e.offsetParent && e.getBoundingClientRect().right > innerWidth)
					.map((e) => e.textContent.trim())
			);
			assert.deepEqual(cut, [], `cut off in the header of ${path} on a screen of ${width}`);
		}
	}
	await context.close();
}

/** The first thing that strangers see: both languages, both themes, all widths. */
async function checkLanding(browser, site) {
	await checkGuide(browser, site);
	await checkDocs(browser, site);
	const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
	const page = await context.newPage();
	page.setDefaultTimeout(20_000);
	page.on('pageerror', (error) => errors.push(`landing page: ${error}`));
	page.on('console', (message) => message.type() === 'error' && errors.push(`landing page: ${message.text()}`));
	await page.route('https://rpc.kevincode.space/**', (route) =>
		route.fulfill({
			headers: { 'Access-Control-Allow-Origin': '*', 'Access-Control-Allow-Headers': '*' },
			json: route.request().postDataJSON()?.map(answerRpc)
		})
	);
	const fits = async (what) => {
		for (const width of [320, 390, 768, 1280, 1920]) {
			await page.setViewportSize({ width, height: 800 });
			const wide = await page.evaluate(() => document.documentElement.scrollWidth);
			assert.ok(wide <= width, `${what} is ${wide} wide on a screen of ${width}`);
			const cut = await page.evaluate(() =>
				[...document.querySelectorAll('header a, header button, header summary')]
					.filter((e) => e.offsetParent && e.getBoundingClientRect().right > innerWidth)
					.map((e) => e.textContent.trim())
			);
			assert.deepEqual(cut, [], `cut off in the header of ${what} on a screen of ${width}`);
		}
		await page.setViewportSize({ width: 1280, height: 800 });
	};
	await page.goto(site);
	await page.getByText('Block 48, 5 minutes ago. Final.').waitFor();
	assert.equal(await page.locator('html').getAttribute('lang'), 'en');
	await fits('the landing page');

	// Every section appears on the way down
	for (const id of ['how', 'quantum', 'finality', 'staking', 'contracts', 'start', 'limits', 'questions']) {
		await page.locator(`#${id} h2`).scrollIntoViewIfNeeded();
		await page.locator(`#${id} .risen, #${id} .head:not(.rise)`).first().waitFor();
	}
	await page.getByText('KOPI', { exact: true }).waitFor();
	await page.getByRole('slider').fill('40');
	await page.getByText('1,000,000,000', { exact: true }).waitFor();
	await page.getByRole('button', { name: 'Measure it on this device' }).click();
	await page.getByText(/^Your device signs in [\d.]+ ms and checks/).waitFor();
	await page.getByText('Does my browser mine?').click();
	await page.getByText(/^No\. It checks signatures/).waitFor();

	// The section stays when the language changes, and so does the theme
	await page.getByRole('button', { name: 'Switch between light and dark' }).click();
	await page.locator('html[data-theme=light]').waitFor();
	await page.locator('#questions').scrollIntoViewIfNeeded();
	await page.evaluate(() => document.getElementById('questions').scrollIntoView({ behavior: 'instant' }));
	await page.getByRole('link', { name: 'Bahasa Indonesia' }).click();
	await page.waitForURL('**/id#questions');
	await page.getByText('Apakah browser saya menambang?').waitFor();
	assert.equal(await page.locator('html').getAttribute('lang'), 'id');
	assert.equal(await page.locator('html').getAttribute('data-theme'), 'light');
	await fits('the Indonesian landing page');
	await page.getByRole('link', { name: 'Kembali ke atas' }).click();
	await page.waitForFunction(() => scrollY === 0);
	// The wallet goes on in the same language
	await page.getByRole('link', { name: 'Buka wallet' }).first().click();
	await page.getByText('Buka aplikasi, jadi node.').waitFor();
	await context.close();

	// Everything is there without scripts, and nothing moves for people who do not want it
	for (const options of [{ javaScriptEnabled: false }, { reducedMotion: 'reduce' }]) {
		const context = await browser.newContext(options);
		const page = await context.newPage();
		await page.route('https://rpc.kevincode.space/**', (route) => route.fulfill({ headers: { 'Access-Control-Allow-Origin': '*' }, json: route.request().postDataJSON()?.map(answerRpc) }));
		await page.goto(site);
		await page.waitForTimeout(1_300);
		const hidden = await page.evaluate(
			() => [...document.querySelectorAll('main h2, main p, main li, main dt')].filter((e) => getComputedStyle(e).opacity !== '1').length
		).catch(() => 0);
		assert.equal(hidden, 0, JSON.stringify(options));
		await context.close();
	}
}

/** Runs in a page of the site that has no node: how the chain is stored. With `change`,
 * it first leaves the database the way an older version would have. */
async function storedChain(change) {
	const done = (request) =>
		new Promise((resolve, reject) => {
			request.onsuccess = () => resolve(request.result);
			request.onerror = () => reject(request.error);
		});
	const db = await done(indexedDB.open('kisinode'));
	const transaction = db.transaction(['chain', 'wallet'], 'readwrite');
	const chain = transaction.objectStore('chain');
	const wallet = transaction.objectStore('wallet');
	const keys = (await done(chain.getAllKeys())).map((key) => new Uint8Array(key));
	const values = await done(chain.getAll());
	const found = {
		old: keys.filter((key) => key[0] !== 255).length,
		records: keys.filter((key) => key[0] === 255).length,
		matched: (await done(wallet.get('owner'))) === (await done(wallet.get('journal')))
	};
	if (change) {
		// The entries that the log adds up to, see chain/src/journal.rs
		const entries = new Map();
		keys.forEach((key, i) => {
			if (key[0] !== 255) return entries.set(String(key), [key, values[i]]);
			const record = values[i];
			const view = new DataView(record.buffer, record.byteOffset);
			let at = record[0] === 2 ? 17 : 1;
			const number = () => view.getUint32((at += 4) - 4, true);
			const bytes = () => {
				const length = number();
				return record.slice(at, (at += length));
			};
			for (let left = number(); left > 0; left--) {
				const key = bytes();
				if (record[at++]) entries.set(String(key), [key, bytes()]);
				else entries.delete(String(key));
			}
		});
		if (change === 'never had a log') {
			chain.clear();
			wallet.delete('journal');
		} else {
			// A record that would make the node start over, if it were still read
			chain.put(new Uint8Array([9]), new Uint8Array([255, 255, 0, 0, 0, 0, 0, 0, 0]));
		}
		for (const [key, value] of entries.values()) chain.put(value, key);
		wallet.put('an older version', 'owner');
	}
	await new Promise((resolve, reject) => {
		transaction.oncomplete = resolve;
		transaction.onabort = () => reject(transaction.error);
	});
	db.close();
	return found;
}

/** The chain stays on the disk through crashes, and moves over from older versions. */
async function checkStorage(site) {
	cli('init', 'store', '--wallet', 'v0.kisi', '--slot-seconds', '1');
	const genesis = JSON.parse(readFileSync(join(dir, 'store/genesis.json'), 'utf8'));
	writeFileSync(join(dir, 'store.kisi'), readFileSync(join(dir, 'v0.kisi')));
	const { api, url } = await startNode('store', []);
	const network = { genesis, upgrades: [], nodes: [url], iceServers: [] };
	const pay = (to) => cli('wallet', 'send', 'v0.kisi', to, '1', '--node', api);
	const profile = join(dir, 'storage-profile');
	const offline = { ...network, nodes: [] };
	const disk = {
		newContext: (options) =>
			chromium.launchPersistentContext(profile, {
				...options,
				args: ['--disable-features=WebRtcHideLocalIpsWithMdns']
			})
	};
	const reopen = async (rules) => Person.open(disk, site, 'Dewi', rules);
	/** Looks at the database while no node has it, and may change it. */
	const inspect = async (person, change) => {
		await person.page.goto(`${site}/network.json`);
		return person.page.evaluate(storedChain, change);
	};

	let dewi = await reopen(network);
	await dewi.createWallet();
	const { address } = dewi;
	for (let balance = 1; balance <= 3; balance++) {
		pay(address);
		await dewi.balance(String(balance));
		// The browser crashes while blocks go on arriving
		await new Promise((resolve) => setTimeout(resolve, Math.random() * 2_000));
		const context = dewi.page.context();
		const closed = new Promise((resolve) => context.on('close', resolve));
		const session = await context.newCDPSession(dewi.page);
		session.send('Browser.crash').catch(() => {});
		await closed;
		dewi = await reopen(network);
		await dewi.balance(String(balance));
	}

	let found = await inspect(dewi, 'never had a log');
	assert.ok(found.records > 0 && found.old === 0 && found.matched, JSON.stringify(found));
	await dewi.page.context().close();
	// Nobody else is there, so it has to come from the disk
	dewi = await reopen(offline);
	await dewi.balance('3');
	found = await inspect(dewi);
	assert.ok(found.records > 0 && found.old === 0 && found.matched, JSON.stringify(found));
	await dewi.page.context().close();
	dewi = await reopen(network);
	pay(address);
	await dewi.balance('4');

	await inspect(dewi, 'took over');
	await dewi.page.context().close();
	dewi = await reopen(offline);
	await dewi.balance('4');
	found = await inspect(dewi);
	assert.ok(found.records > 0 && found.old === 0 && found.matched, JSON.stringify(found));
	await dewi.page.context().close();
}

/** A validator that lives in a browser. Every block here needs its vote, so the chain
 * itself proves that it works. */
async function checkValidator(browser, site) {
	cli('init', 'val', '--wallet', 'v0.kisi', '--slot-seconds', '1');
	const staking = {
		period_slots: 12,
		max_validators: 4,
		min_stake: '100',
		unbonding_periods: 1,
		min_total_stake: '1000',
		min_validators: 3,
		faucet: null
	};
	const upgrades = [{ slot: 3, staking }];
	const json = readFileSync(join(dir, 'val/genesis.json'), 'utf8');
	writeFileSync(join(dir, 'val.kisi'), readFileSync(join(dir, 'v0.kisi')));
	const second = /kisi\w{33}/.exec(cli('wallet', 'create', 'val2.kisi'))[0];
	mkdirSync(join(dir, 'val2'));
	writeFileSync(join(dir, 'val2/genesis.json'), json);
	for (const name of ['val', 'val2']) {
		writeFileSync(join(dir, name, 'upgrades.json'), JSON.stringify(upgrades));
	}
	const { api, url } = await startNode('val', []);
	const other = await startNode('val2', [url]);
	const first = /kisi\w{33}/.exec(cli('wallet', 'show', 'v0.kisi', '--node', api))[0];
	const network = {
		genesis: JSON.parse(json),
		upgrades,
		nodes: [url, other.url],
		iceServers: []
	};
	const indah = await Person.open(browser, site, 'Indah', network);
	const { page } = indah;
	page.on('dialog', (question) => question.accept());
	await indah.createWallet();
	const pay = (to, amount) => cli('wallet', 'send', 'v0.kisi', to, amount, '--node', api);
	pay(second, '2000');
	pay(indah.address, '1500');
	cli('stake', 'register', 'val2.kisi', '1000', '--commission', '10', '--node', api);
	cli('stake', 'delegate', 'v0.kisi', '1000', first, '--node', api);
	await indah.balance('1,500');

	const dialog = page.getByRole('dialog');
	const card = page.getByTestId('validator');
	const state = (name) => page.locator(`[data-testid=validator][data-state=${name}]`).waitFor({ timeout: 60_000 });
	const unlock = async (person, text) => {
		await person.page.getByRole('dialog').getByLabel('Password').fill(PASSWORD);
		await person.page.getByRole('dialog').getByRole('button', { name: text, exact: true }).click();
	};
	await indah.open('validator');
	await page.getByRole('link', { name: /^Run a validator/ }).click();
	await page.getByLabel('Own stake').fill('1495');
	await page.getByText(/^You need 100 KISI for the stake and 10 KISI/).waitFor();
	await page.getByLabel('Own stake').fill('99');
	await page.getByText('A validator needs at least 100 KISI.').waitFor();
	await page.getByLabel('Own stake').fill('1000');
	await indah.picture('validator-register');
	await indah.button('Register').click();
	await dialog.getByLabel('Password').waitFor();
	await indah.picture('validator-register-check');
	await unlock(indah, 'Register now');
	await state('off');
	await indah.picture('validator-off');
	await indah.button('Start').click();
	await indah.picture('validator-start');
	await dialog.getByLabel('Password').fill('not the password');
	await dialog.getByRole('button', { name: 'Start', exact: true }).click();
	await dialog.getByText('Wrong password.').waitFor();
	await unlock(indah, 'Start');
	await state('waits');
	await indah.picture('validator-waits');
	await state('votes');
	await page.getByRole('heading', { name: 'Active' }).waitFor();
	await indah.picture('validator-votes');

	// The three have the same stake, so nothing is final without the browser
	const height = async () => (await (await fetch(`${api}/status`)).json()).height;
	const before = await height();
	pay(second, '1');
	assert.ok((await height()) > before);
	const { signers, proposer } = await (await fetch(`${api}/blocks/latest`)).json();
	assert.ok([...signers, proposer].includes(indah.address), 'its vote is missing');
	await page.getByText('Last seen in block').waitFor();

	// The tab is loaded again. Everybody waits, until the wallet is unlocked
	await page.reload();
	await indah.open('');
	await page.getByRole('link', { name: 'Validator Stopped, but still expected' }).click();
	await state('missed');
	await indah.picture('validator-missed');
	const waiting = start(kisinode, ['wallet', 'send', 'v0.kisi', second, '2', '--node', api], /in block/, { cwd: dir });
	const stuck = await height();
	await new Promise((resolve) => setTimeout(resolve, 3_000));
	assert.equal(await height(), stuck);
	await indah.button('Start').click();
	await unlock(indah, 'Start');
	await state('votes');
	await waiting;

	// The same wallet on a phone gives up, and the first one goes on
	const phone = await Person.open(browser, site, 'Phone', network);
	await phone.restoreWallet(indah.words);
	await phone.open('validator/run');
	await phone.button('Start').click();
	await unlock(phone, 'Start');
	await phone.page.getByText(/^Another device runs this validator/).waitFor({ timeout: 40_000 });
	await phone.picture('validator-other-device');
	await phone.page.context().close();
	assert.equal(await card.getAttribute('data-state'), 'votes');

	// It leaves without anybody noticing, once the others have enough stake
	cli('stake', 'delegate', 'v0.kisi', '3000', first, '--node', api);
	await indah.button('Stop').click();
	await indah.picture('validator-stop');
	await dialog.getByRole('button', { name: 'Stop properly' }).click();
	await state('leaving');
	await indah.picture('validator-leaving');
	await page.getByRole('heading', { name: 'Safe to close' }).waitFor({ timeout: 60_000 });
	await indah.picture('validator-safe');
	const last = await height();
	pay(second, '3');
	assert.ok((await height()) > last);
	assert.deepEqual(await page.evaluate(() => navigator.storage && indexedDB.databases().then((all) => all.length)), 1);
	await indah.checkLayout(['validator/run', 'validator', ''], 'validator');
	await page.context().close();
}

/** Signs once, and then pays without the password as long as the limits allow it. */
async function checkSessions(browser, site) {
	cli('init', 'small', '--wallet', 'v0.kisi', '--slot-seconds', '2');
	const genesis = JSON.parse(readFileSync(join(dir, 'small/genesis.json'), 'utf8'));
	const rules = { ...genesis.rules, gas_limit: 60_000_000 };
	const upgrades = [{ slot: 1, contracts: true, extended: true, rules }];
	writeFileSync(join(dir, 'small/upgrades.json'), JSON.stringify(upgrades));
	writeFileSync(join(dir, 'small.kisi'), readFileSync(join(dir, 'v0.kisi')));
	const { api, url } = await startNode('small', []);
	const network = { genesis, upgrades, nodes: [url], iceServers: [] };
	const joko = await Person.open(browser, site, 'Joko', network);
	await joko.createWallet();
	const pay = (to, amount) => cli('wallet', 'send', 'v0.kisi', to, amount, '--node', api);
	pay(joko.address, '100');
	await joko.balance('100');
	const { page } = joko;
	const main = page.locator('main');
	const dialog = page.getByRole('dialog');
	const unlock = async (submit) => {
		await dialog.getByLabel('Password').fill(PASSWORD);
		await dialog.getByRole('button', { name: submit }).click();
		await dialog.waitFor({ state: 'detached' });
	};

	await joko.open('settings/sessions');
	await page.getByText('There is no open session.').waitFor();
	await joko.button('Start a session').click();
	await joko.picture('sessions-new');
	await joko.button('Review').click();
	await dialog.getByText('Anybody').waitFor();
	await joko.picture('sessions-review');
	await unlock('Start now');
	await main.getByText('Your session').waitFor();
	await main.getByText('10 KISI').waitFor();
	await joko.picture('sessions');

	// Somebody who has an account already, or the first payment would cost more
	const receiver = /kisi\w{33}/.exec(cli('wallet', 'show', 'v0.kisi', '--node', api))[0];
	const send = async (amount, to) => {
		await joko.open('send');
		await page.getByLabel('To', { exact: true }).fill(to);
		for (const key of amount) await joko.button(key).click();
		await joko.button('Review').click();
		await joko.button('Send now').waitFor();
	};
	for (const amount of ['1', '2']) {
		await send(amount, receiver);
		assert.equal(await dialog.getByLabel('Password').count(), 0);
		await dialog.getByText('No password needed.').waitFor();
		await joko.picture('sessions-send');
		await joko.button('Send now').click();
		await joko.included();
	}
	await page.getByText('One-time key of a session').waitFor();
	await joko.picture('sessions-transaction');
	const facts = await main.innerText();
	const [, used] = /Gas used\s+([\d,.]+) of/.exec(facts);
	assert.equal(used.replace(/\D/g, ''), '186600');

	// More than the session may spend
	await send('9', receiver);
	assert.equal(await dialog.getByLabel('Password').count(), 1);
	// A key that has signed something else already must not sign again
	await page.evaluate(async () => {
		const done = (request) =>
			new Promise((resolve, reject) => {
				request.onsuccess = () => resolve(request.result);
				request.onerror = () => reject(request.error);
			});
		const db = await done(indexedDB.open('kisinode'));
		const store = db.transaction('wallet', 'readwrite').objectStore('wallet');
		const [session] = await done(store.get('sessions'));
		if (Object.keys(session.used).join() !== '0,1') throw new Error(JSON.stringify(session.used));
		session.used[2] = 'another transaction';
		await done(store.put([session], 'sessions'));
		db.close();
	});
	await send('1', receiver);
	assert.equal(await dialog.getByLabel('Password').count(), 1);

	await joko.open('settings/sessions');
	await main.getByText('2 of 256').waitFor();
	await joko.button('End the session').click();
	await unlock('End the session');
	await page.getByText('There is no open session.').waitFor();
	await joko.open('history');
	await main.getByText('End a session').waitFor();
	await joko.checkLayout(['settings/sessions'], 'sessions');
	await page.context().close();
}

/** A website of somebody else, which uses the library and never sees a key. */
/** Payments that only the validator may see (kips/kip-21.md). The wallet talks to a server,
 * which has another neighbor. */
async function checkHidden(browser, site) {
	cli('init', 'hidden', '--wallet', 'v0.kisi', '--slot-seconds', '2');
	writeFileSync(join(dir, 'hidden.kisi'), readFileSync(join(dir, 'v0.kisi')));
	const genesis = JSON.parse(readFileSync(join(dir, 'hidden/genesis.json'), 'utf8'));
	const upgrades = [{ slot: 1, contracts: true, extended: true }];
	writeFileSync(join(dir, 'hidden/upgrades.json'), JSON.stringify(upgrades));
	for (const name of ['server', 'neighbor']) {
		cli('wallet', 'create', `${name}.kisi`);
		mkdirSync(join(dir, name));
		for (const file of ['genesis.json', 'upgrades.json']) {
			writeFileSync(join(dir, name, file), readFileSync(join(dir, 'hidden', file)));
		}
	}
	const validator = await startNode('hidden', []);
	const server = await startNode('server', [validator.url]);
	const neighbor = await startNode('neighbor', [validator.url, server.url]);
	const outside = 'https://rpc.kevincode.space';
	const network = { genesis, upgrades, nodes: [server.url], iceServers: [], rpc: outside };
	const hana = await Person.open(browser, site, 'Hana', network);
	const { page } = hana;
	const methods = [];
	await page.context().route(`${outside}/**`, async (route) => {
		if (route.request().method() !== 'POST') return route.continue();
		const body = route.request().postData();
		methods.push(JSON.parse(body).method);
		const answer = await fetch(server.rpc, { method: 'POST', headers: { 'content-type': 'application/json' }, body });
		await route.fulfill({ json: await answer.json(), headers: { 'access-control-allow-origin': '*' } });
	});
	await hana.createWallet();
	cli('wallet', 'send', 'v0.kisi', hana.address, '20', '--node', validator.api);
	await hana.balance('20');
	const other = /kisi\w{33}/.exec(cli('wallet', 'show', 'neighbor.kisi', '--node', neighbor.api))[0];
	const ask = async (node, method, ...params) => {
		const body = JSON.stringify({ jsonrpc: '2.0', id: 1, method, params });
		const headers = { 'content-type': 'application/json' };
		return (await (await fetch(node.rpc, { method: 'POST', headers, body })).json()).result;
	};
	const dialog = page.getByRole('dialog');
	const review = async (amount) => {
		await hana.open(`send?to=${other}`);
		await page.getByLabel('Amount').fill(amount);
		await hana.button('Review').click();
		await dialog.getByLabel('Password').fill(PASSWORD);
	};
	const hide = () => dialog.getByRole('switch', { name: 'Send privately' }).click();

	validator.signal('SIGSTOP');
	await review('3');
	await dialog.getByText('Everybody can see this transaction while it waits.').waitFor();
	await hide();
	await dialog.getByText('Only our server and the validators see it').waitFor();
	await hana.picture('hidden-review');
	await hana.button('Send now').click();
	await page.getByText('Only our server and the validators know').waitFor();
	await hana.picture('hidden-waiting');
	const id = `0x${new URL(page.url()).searchParams.get('id')}`;
	assert.ok(await ask(server, 'kisi_getPrivateTransaction', id));
	await page.waitForTimeout(3_000);
	for (const node of [server, neighbor]) {
		assert.equal((await ask(node, 'txpool_status')).pending, '0x0');
		assert.equal(await ask(node, 'eth_getTransactionByHash', id), null);
	}
	assert.equal(await ask(neighbor, 'kisi_getPrivateTransaction', id), null);
	// The next one would get the same number, whether it is private or not
	for (const isPrivate of [false, true]) {
		await review('1');
		if (isPrivate) await hide();
		await hana.button('Send now').click();
		await dialog.getByText('A private transaction of yours is still waiting').waitFor();
	}
	await hana.open(`transaction?id=${id.slice(2)}`);
	await page.getByText('Only our server and the validators know').waitFor();
	validator.signal('SIGCONT');
	await page.locator('[data-included=true]').waitFor();
	assert.equal(BigInt((await ask(neighbor, 'eth_getTransactionByHash', id)).value), 3n * 10n ** 18n);
	await review('1');
	await hana.button('Send now').click();
	await hana.included();

	// Without a validator, nothing is sent at all. Least of all to everybody
	validator.stop();
	await page.waitForTimeout(1_000);
	const sent = methods.filter((method) => method === 'kisi_sendTransaction').length;
	await review('2');
	await hide();
	await hana.button('Send now').click();
	await dialog.getByText('Nothing was sent').waitFor();
	assert.equal(methods.filter((method) => method === 'kisi_sendTransaction').length, sent + 1);
	assert.equal((await ask(server, 'txpool_status')).pending, '0x0');
	assert.equal(await page.evaluate(() => JSON.parse(localStorage.getItem('kisinode-settings')).hidden.length), 1);
	await page.context().close();
	server.stop();
	neighbor.stop();
	log('private payments are only seen by validators');
}

async function checkConnect(browser, site) {
	cli('init', 'dapp', '--wallet', 'v0.kisi', '--slot-seconds', '2');
	const genesis = JSON.parse(readFileSync(join(dir, 'dapp/genesis.json'), 'utf8'));
	const rules = { ...genesis.rules, gas_limit: 60_000_000 };
	const upgrades = [{ slot: 1, contracts: true, extended: true, services: true, rules }];
	writeFileSync(join(dir, 'dapp/upgrades.json'), JSON.stringify(upgrades));
	writeFileSync(join(dir, 'dapp.kisi'), readFileSync(join(dir, 'v0.kisi')));
	const { api, url, rpc } = await startNode('dapp', []);
	const network = { genesis, upgrades, nodes: [url], iceServers: [], rpc: 'https://rpc.kevincode.space' };
	const kiki = await Person.open(browser, site, 'Kiki', network);
	await kiki.createWallet();
	cli('wallet', 'send', 'v0.kisi', kiki.address, '20', '--node', api);
	await kiki.balance('20');
	const compiled = join(import.meta.dirname, '../../contracts/build/Lottery.json');
	const deployed = cli('contract', 'deploy', 'v0.kisi', compiled, '--node', api);
	const contract = /0x\w{40}\b/.exec(deployed)[0];

	const context = kiki.page.context();
	await context.route('**/network.json', (route) => route.fulfill({ json: network }));
	/** Whether the node pretends to belong to another network. */
	let lies = false;
	const relay = async (route) => {
		if (route.request().method() !== 'POST') return route.continue();
		const body = route.request().postData();
		const answer = await fetch(rpc, { method: 'POST', headers: { 'content-type': 'application/json' }, body });
		const json = await answer.json();
		if (lies && json.result?.chainId) json.result.chainId = '0x1';
		await route.fulfill({ json, headers: { 'access-control-allow-origin': '*' } });
	};
	await context.route('https://rpc.kevincode.space/**', relay);
	await context.route(`${rpc}/**`, relay);
	const files = { '/': '../../sdk/example/index.html', '/kisinode.js': '../static/sdk/0.1/kisinode.js' };
	files['/contracts.js'] = '../static/sdk/0.1/contracts.js';
	const bundle = await Bun.build({ entrypoints: [join(import.meta.dirname, 'viem.ts')], target: 'browser' });
	assert.ok(bundle.success);
	const other = Bun.serve({
		port: 0,
		fetch: (request) => {
			const { pathname } = new URL(request.url);
			const html = { headers: { 'content-type': 'text/html' } };
			if (pathname === '/viem') return new Response('<script type="module" src="/viem.js"></script>', html);
			if (pathname === '/viem.js') return new Response(bundle.outputs[0]);
			const path = files[pathname];
			return path ? new Response(Bun.file(join(import.meta.dirname, path))) : new Response('', { status: 404 });
		}
	});
	const query = new URLSearchParams({ sdk: '/kisinode.js', wallet: site, rpc, contract });
	const page = await context.newPage();
	page.setDefaultTimeout(20_000);
	page.on('pageerror', (error) => errors.push(`website: ${error}`));
	await page.goto(`http://127.0.0.1:${other.port}/?${query}`);
	const says = (text) => page.locator('#log').getByText(text).waitFor();
	/** Clicks on the website, and does something in the window that opens. */
	const ask = async (button, picture, act) => {
		const [popup] = await Promise.all([
			page.waitForEvent('popup'),
			page.getByRole('button', { name: button }).click()
		]);
		popup.setDefaultTimeout(20_000);
		popup.on('pageerror', (error) => errors.push(`window: ${error}`));
		await popup.getByText(`127.0.0.1:${other.port}`, { exact: true }).waitFor();
		const closed = popup.waitForEvent('close');
		await act(popup, async () => {
			if (picture && screenshots) await popup.screenshot({ path: join(screenshots, `${picture}.png`) });
		});
		await closed;
	};
	const sign = async (popup, picture) => {
		await popup.getByLabel('Password').waitFor();
		await picture();
		await popup.getByLabel('Password').fill(PASSWORD);
		await popup.getByRole('button', { name: 'Approve and sign' }).click();
	};

	await ask('Connect wallet', '', (popup) => popup.getByRole('button', { name: 'Reject' }).click());
	await says('the user has said no');
	await ask('Connect wallet', 'connect', async (popup, picture) => {
		await popup.getByText('It will know your address and balance').waitFor();
		await picture();
		await popup.getByRole('button', { name: 'Connect', exact: true }).click();
	});
	await says('Hello 0x');
	await ask('Sign in', 'connect-message', async (popup, picture) => {
		await popup.getByText('Sign in to 127.0.0.1').waitFor();
		await sign(popup, picture);
	});
	await says('You are signed in');
	lies = true;
	await ask('Take a seat', 'connect-refused', async (popup, picture) => {
		await popup.getByText('the node belongs to another network').waitFor();
		assert.equal(await popup.getByLabel('Password').count(), 0);
		await picture();
		await popup.getByRole('button', { name: 'Reject' }).click();
	});
	lies = false;
	await ask('Take a seat', 'connect-send', async (popup, picture) => {
		await popup.getByText('0.1 KISI').first().waitFor();
		await sign(popup, picture);
	});
	await says('You have a seat');
	await ask('Play for an hour', '', async (popup) => {
		await popup.getByText('This website will send transactions without asking you').waitFor();
		await popup.getByRole('button', { name: 'Reject' }).click();
	});
	await says('the user has said no');
	await ask('Play for an hour', 'connect-session', sign);
	await says('The session is open');

	// From here on, no window opens. The keys survive a reload
	const windows = context.pages().length;
	await page.reload();
	lies = true;
	await page.getByRole('button', { name: 'Take all free seats' }).click();
	await says('the node belongs to another network');
	lies = false;
	await page.getByRole('button', { name: 'Take all free seats' }).click();
	await page.getByText('3 of 3 seats are taken').waitFor();
	await page.getByRole('button', { name: 'Draw the winner' }).click();
	await says('One more block is needed');
	await page.getByRole('button', { name: 'Draw the winner' }).click();
	await says('There is a winner');
	await page.getByRole('button', { name: 'Take a seat' }).click();
	await page.getByText('Round 2: 1 of 3 seats are taken').waitFor();
	assert.equal(context.pages().length, windows);

	// The wallet knows about all this, and its node has never stopped
	await kiki.page.getByText('1 connected').waitFor();
	await kiki.open('settings/sessions');
	await kiki.page.getByText(`127.0.0.1:${other.port}`).waitFor();
	await kiki.page.getByText('4 of 256').waitFor();
	await ask('Ask me again', 'connect-close', sign);
	await says('Every transaction needs your approval again');
	await kiki.page.getByText('There is no open session.').waitFor();

	// The same page with a lottery that the network draws, and a player who has a name
	if (screenshots) await page.screenshot({ path: join(screenshots, 'connect-lottery.png'), fullPage: true });
	const drawn = /0x\w{40}\b/.exec(cli('contract', 'deploy', 'v0.kisi', compiled.replace('Lottery', 'VrfLottery'), '--node', api))[0];
	const send = (...what) => cli('contract', 'call', 'v0.kisi', ...what, '--node', api);
	const names = '0x4b49534900000000000000000000000000000005';
	const [word, secret] = [`0x62756469${'0'.repeat(56)}`, `0x${'11'.repeat(32)}`];
	const me = `0x${/0x(\w{40})\b/.exec(cli('wallet', 'show', 'v0.kisi', '--node', api))[1]}`;
	const commitment = cli('contract', 'read', names, 'commitmentOf(bytes32,address,bytes32) returns (bytes32)', word, me, secret, '--node', api);
	send(names, 'commit(bytes32)', commitment.trim());
	send(names, 'register(bytes32,address,uint8,bytes32)', word, me, '1', secret, '--value', '100');
	send(names, 'setPrimary(bytes32)', word);
	send(drawn, 'join()', '--value', '0.1');
	query.set('contract', drawn);
	await page.goto(`http://127.0.0.1:${other.port}/?${query}`);
	await page.getByText(`budi.kisi (${me})`).waitFor();
	if (screenshots) await page.screenshot({ path: join(screenshots, 'connect-names.png'), fullPage: true });
	await ask('Take all free seats', '', sign);
	await ask('Draw the winner', '', sign);
	await page.getByText(/It arrived in block \d+, from block \d+\. The winner is .*0x/).waitFor();
	if (screenshots) await page.screenshot({ path: join(screenshots, 'connect-drawn.png'), fullPage: true });

	// Another library instead of ours, and more than one call at a time
	const viem = await context.newPage();
	viem.setDefaultTimeout(20_000);
	viem.on('pageerror', (error) => errors.push(`viem: ${error}`));
	await viem.goto(`http://localhost:${other.port}/viem?${query}`);
	const receiver = `0x${'33'.repeat(20)}`;
	const step = async (name, act) => {
		const [popup, result] = await Promise.all([
			viem.waitForEvent('popup').then(async (popup) => {
				popup.setDefaultTimeout(20_000);
				await act(popup);
			}),
			viem.evaluate(([name, receiver]) => window.steps[name](receiver), [name, receiver])
		]);
		return result;
	};
	const approve = (popup) => sign(popup, () => {});
	await step('connect', (popup) => popup.getByRole('button', { name: 'Connect', exact: true }).click());
	assert.match(await step('pay', approve), /^0x\w{64}$/);
	assert.equal(await step('typed', approve), '[true,false]');
	const pictured = async (popup) => {
		await popup.getByText('2 steps with one signature').waitFor();
		await sign(popup, async () => {
			if (screenshots) await popup.screenshot({ path: join(screenshots, 'connect-steps.png'), fullPage: true });
		});
	};
	assert.equal(await step('calls', pictured), 'success 1');
	const paid = await fetch(rpc, {
		method: 'POST',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'eth_getBalance', params: [receiver, 'latest'] })
	});
	assert.equal(BigInt((await paid.json()).result), 325n * 10n ** 16n);
	await viem.close();
	log('viem can use the wallet of another website');

	await kiki.open('settings/sites');
	await kiki.page.getByText(`localhost:${other.port}`).waitFor();
	await kiki.button('Disconnect').first().click();
	await kiki.picture('sites');
	await kiki.button('Disconnect').click();
	await kiki.page.getByText('No website is connected.').waitFor();
	const [refused] = await Promise.all([
		page.waitForEvent('popup'),
		page.getByRole('button', { name: 'Sign in' }).click()
	]);
	await says('this account is not connected to this website');
	assert.ok(refused.isClosed());
	await page.getByRole('button', { name: 'Connect wallet' }).waitFor();
	await kiki.checkLayout(['settings/sites'], 'sites');
	other.stop(true);
	await context.close();
	log('another website can connect, sign in, and play in a session');
}

/** The website for computers. It shares the wallet and the node with the one for phones. */
async function checkDesktop(browser, site) {
	cli('init', 'desk', '--wallet', 'v0.kisi', '--slot-seconds', '2');
	const genesis = JSON.parse(readFileSync(join(dir, 'desk/genesis.json'), 'utf8'));
	const rules = { ...genesis.rules, gas_limit: 60_000_000 };
	const staking = {
		period_slots: 8,
		max_validators: 4,
		min_stake: '100',
		unbonding_periods: 1,
		min_total_stake: '200',
		min_validators: 1,
		faucet: null
	};
	const upgrades = [{ slot: 1, contracts: true, extended: true, staking, rules }];
	writeFileSync(join(dir, 'desk/upgrades.json'), JSON.stringify(upgrades));
	writeFileSync(join(dir, 'desk.kisi'), readFileSync(join(dir, 'v0.kisi')));
	const { api, url } = await startNode('desk', []);
	// Without the explorer and the public node, so the pages have to do without them
	const network = { genesis, upgrades, nodes: [url], iceServers: [] };
	const viewport = { width: 1440, height: 900 };
	const lisa = await Person.open(browser, site, 'Lisa', network, { viewport });
	const { page } = lisa;
	await lisa.createWallet();
	cli('wallet', 'send', 'v0.kisi', lisa.address, '500', '--node', api);
	await lisa.balance('500');

	// The other website is offered once, and it is at the same page
	await lisa.open('settings');
	await lisa.button('Open it').click();
	await page.waitForURL('**/desktop/settings');
	const at = (path) => `${site}/desktop${path}`;
	await page.goto(`${site}/app/stake`);
	await page.waitForURL('**/desktop/stake');

	// Everything without the mouse
	const search = async (text) => {
		await page.keyboard.press('Control+K');
		await page.getByRole('combobox').fill(text);
	};
	await search('dark');
	await page.keyboard.press('Enter');
	await page.locator('html[data-theme=black]').waitFor();
	await search('1');
	await page.getByRole('option', { name: 'Look for 1 on the chain' }).click();
	await page.waitForURL('**/desktop/block?n=1');
	await search(lisa.address);
	await page.keyboard.press('Enter');
	await page.waitForURL(`**/desktop/address?a=${lisa.address}`);
	await search('receive');
	await lisa.picture('desktop-search');
	await page.keyboard.press('Escape');
	await page.getByRole('combobox').waitFor({ state: 'detached' });

	// Two people with one signature, from a list that has a wrong line at first
	const [one, two] = ['pay1', 'pay2'].map((name) => /kisi\w{33}/.exec(cli('wallet', 'create', `${name}.kisi`))[0]);
	const dialog = page.getByRole('dialog');
	await page.goto(at('/send'));
	await lisa.button('Paste a list').click();
	const list = dialog.getByLabel('List');
	await list.fill(`${one}, 3\nnobody 2`);
	await lisa.button('Use this list').click();
	await dialog.getByText('nobody is neither a contact nor a correct address.').waitFor();
	await list.fill(`${one}, 3\n${two} 2`);
	await lisa.button('Use this list').click();
	await lisa.button('Review and send').click();
	await dialog.getByText('Check these 2 payments').waitFor();
	await dialog.getByLabel('Password').fill(PASSWORD);
	await lisa.button('Send now').click();
	await page.waitForURL('**/desktop/transaction?id=*');
	await lisa.included();
	await lisa.picture('desktop-sent');

	// The uptime comes from KisiScan, which this network only has for a short visit
	const explorer = 'https://kisiscan.kevincode.space';
	const validator = /kisi\w{33}/.exec(cli('wallet', 'show', 'v0.kisi', '--node', api))[0];
	const now = Math.floor(Date.now() / 1000);
	const uptime = {
		device: 'phone',
		since: now - 8 * 24 * 3600,
		last: now - 60,
		day: 0.875,
		week: 0.9375,
		month: 0.91,
		hours: '1'.repeat(150) + '000' + '1'.repeat(15)
	};
	const scan = (route) => {
		const asked = new URL(route.request().url()).pathname === '/api/v1/validators';
		const json = asked ? { validators: [{ address: validator, uptime }] } : null;
		return route.fulfill({ json, headers: { 'Access-Control-Allow-Origin': '*' } });
	};
	network.explorer = explorer;
	await page.context().route(`${explorer}/**`, scan);
	const main = page.locator('main');
	const shows = async () => {
		await main.getByText('93.7%', { exact: true }).waitFor();
		await main.getByText('Browser on a phone').waitFor();
	};
	await page.goto(at('/stake'));
	await shows();
	await lisa.picture('desktop-uptime');
	// A wide window would lead back to the website for computers
	await page.setViewportSize({ width: 390, height: 844 });
	await page.goto(`${site}/app/validator`);
	await shows();
	await lisa.picture('desktop-uptime-mobile');
	delete network.explorer;
	await page.context().unroute(`${explorer}/**`, scan);
	await page.setViewportSize(viewport);

	await page.goto(at('/history'));
	const link = await page.locator('a[href*="transaction?id="]').first().getAttribute('href');
	const pages = [...PAGES, 'developer', 'developer/scheduled', 'developer/random', 'stake', 'stake/delegate', 'validator/run', 'contracts', 'contracts/deploy', 'contracts/token', 'explore/accounts', 'explore/tokens', 'settings/sessions', 'settings/sites'];
	for (const [width, change] of [
		[1440, { theme: 'dark', night: 'dim', language: 'en' }],
		[1024, { theme: 'light', language: 'id', decimal: ',' }]
	]) {
		await page.setViewportSize({ ...viewport, width });
		await page.evaluate((change) => {
			const stored = JSON.parse(localStorage.getItem('kisinode-settings') ?? '{}');
			localStorage.setItem('kisinode-settings', JSON.stringify({ ...stored, ...change }));
		}, change);
		for (const name of pages) {
			const path = name.replace('ID', link.split('id=')[1]).replace('ADDRESS', lisa.address);
			await page.goto(at(path && `/${path}`));
			// The status only appears after the node has started
			await page.locator('footer a').waitFor();
			await page.waitForTimeout(250);
			const wide = await page.evaluate(() =>
				[...document.querySelectorAll('body *')]
					.filter((element) => !element.closest('.scroller') && element.getBoundingClientRect().right > innerWidth + 1)
					.map((element) => element.outerHTML.slice(0, 120))
			);
			assert.deepEqual(wide, [], `${path} at ${width}`);
			assert.notEqual(await page.locator('header h1').textContent(), '', path);
			// Nobody leaves this website by accident
			const leaving = await page.locator('main a[href^="/app"]').count();
			assert.equal(leaving, 0, path);
			await lisa.picture(['desktop', width, name.replace(/\?.*/, '').replaceAll('/', '-') || 'overview'].join('-'));
		}
	}

	await page.goto(at('/stake'));
	await page.getByRole('link', { name: 'Versi mobile' }).click();
	await page.waitForURL('**/app/stake');
	await page.reload();
	await page.locator('main').waitFor();
	assert.equal(new URL(page.url()).pathname, '/app/stake');
	// A link of a computer that somebody opens on a phone
	await page.setViewportSize({ width: 390, height: 844 });
	await page.goto(at('/stake'));
	await page.waitForURL('**/app/stake');
	await page.context().close();
	log('the website for computers has every page, and works without the mouse');
}

/** Names, payments to many and scheduled calls, which come with the upgrade with services. */
async function checkNames(browser, site) {
	cli('init', 'svc', '--wallet', 'v0.kisi', '--slot-seconds', '2');
	const genesis = JSON.parse(readFileSync(join(dir, 'svc/genesis.json'), 'utf8'));
	const rules = { ...genesis.rules, gas_limit: 60_000_000 };
	const upgrades = [{ slot: 1, contracts: true, extended: true, services: true, revised: true, rules }];
	writeFileSync(join(dir, 'svc/upgrades.json'), JSON.stringify(upgrades));
	writeFileSync(join(dir, 'svc.kisi'), readFileSync(join(dir, 'v0.kisi')));
	const { api, url, rpc } = await startNode('svc', []);
	const network = { genesis, upgrades, nodes: [url], iceServers: [] };
	const viewport = { width: 1440, height: 900 };
	const [mira, nino] = [
		await Person.open(browser, site, 'Mira', network, { viewport }),
		await Person.open(browser, site, 'Nino', network, { viewport })
	];
	for (const person of [mira, nino]) {
		await person.createWallet();
		cli('wallet', 'send', 'v0.kisi', person.address, '100', '--node', api);
		await person.balance('100');
	}
	const ask = async (method, ...params) => {
		const body = JSON.stringify({ jsonrpc: '2.0', id: 1, method, params });
		const headers = { 'content-type': 'application/json' };
		return (await (await fetch(rpc, { method: 'POST', headers, body })).json()).result;
	};
	const go = (person, path) => person.page.goto(`${site}/desktop/${path}`);
	const dialogOf = (person) => person.page.getByRole('dialog');
	const sign = async (person, button) => {
		const dialog = dialogOf(person);
		await dialog.getByLabel('Password').fill(PASSWORD);
		await dialog.getByRole('button', { name: button }).click();
	};
	const done = async (person) => {
		await person.page.waitForURL('**/transaction?id=*');
		await person.page.locator('[data-included=true]').waitFor();
	};

	// Registering is one action, also with a closed tab between its two steps
	const name = 'mira-test.kisi';
	await go(mira, 'names');
	await mira.page.getByLabel('Find a name').fill(name);
	await mira.button('Search').click();
	await mira.button('Register').click();
	await sign(mira, 'Register');
	await mira.page.waitForFunction(
		() => JSON.parse(localStorage.getItem('kisinode-settings')).registrations[0]?.commit
	);
	const context = mira.page.context();
	await mira.page.close();
	mira.page = await context.newPage();
	mira.page.setDefaultTimeout(20_000);
	mira.page.on('pageerror', (error) => errors.push(`Mira: ${error}`));
	await mira.page.route('**/network.json', (route) => route.fulfill({ json: network }));
	await go(mira, 'names');
	await mira.page.getByText(`The registration of ${name} is not finished.`).waitFor();
	await mira.picture('names-unfinished');
	await mira.button('Finish it').click();
	await sign(mira, 'Register');
	// A minute has to pass in between (kips/kip-20.md)
	await mira.page.getByText(`${name} is reserved.`).waitFor();
	await mira.picture('names-waiting');
	await mira.page.getByText(`${name} is yours.`).waitFor({ timeout: 100_000 });
	const own = mira.page.getByRole('region', { name });
	await own.getByRole('button', { name: 'Show this name for my address' }).click();
	await sign(mira, 'Send now');
	await done(mira);
	await go(mira, `address?a=${mira.address}`);
	await mira.page.getByText(name).waitFor();
	log('a name is registered with one password, also with a closed tab in between');

	// Given away, the new owner finds it in the own history
	await go(mira, 'names');
	await own.getByRole('button', { name: 'Transfer' }).click();
	await dialogOf(mira).getByLabel('New owner').fill(nino.address);
	await mira.button('Continue').click();
	await sign(mira, 'Send now');
	await done(mira);
	const [one, two] = ['name1', 'name2'].map((file) => /kisi\w{33}/.exec(cli('wallet', 'create', `${file}.kisi`))[0]);
	const lead = async (address) => {
		await go(nino, 'names');
		await nino.page.getByRole('region', { name }).getByRole('button', { name: 'Change target' }).click();
		await dialogOf(nino).getByLabel('Address that the name leads to').fill(address);
		await nino.button('Continue').click();
		await sign(nino, 'Send now');
		await done(nino);
	};

	// KisiScan only helps to find names. Each one is checked with the own node
	const explorer = 'https://kisiscan.kevincode.space';
	const claimed = ['mira-test.kisi', 'somebody-else.kisi'];
	const scan = (route) => {
		const asked = new URL(route.request().url()).pathname === '/api/v1/names';
		const json = asked ? claimed.map((name) => ({ name })) : null;
		return route.fulfill({ json, headers: { 'Access-Control-Allow-Origin': '*' } });
	};
	network.explorer = explorer;
	await mira.page.context().route(`${explorer}/**`, scan);
	const asked = mira.page.waitForResponse((response) => response.url().includes('/api/v1/names?owner='));
	await go(mira, 'names');
	await asked;
	await mira.page.getByText('You have no names yet.').waitFor();
	await mira.page.waitForTimeout(1_000);
	assert.equal(await mira.page.getByRole('region').filter({ hasText: '.kisi' }).count(), 0);
	delete network.explorer;
	await mira.page.context().unroute(`${explorer}/**`, scan);

	// The name is looked up again before signing, and compared with the last payment
	const review = async () => {
		await go(mira, 'send');
		await mira.page.getByLabel('Recipient 1', { exact: true }).fill(name);
		await mira.page.getByLabel('Amount for recipient 1, in KISI').fill('1');
		await mira.button('Review and send').click();
		await dialogOf(mira).getByText('Check this payment').waitFor();
	};
	await review();
	await lead(one);
	await sign(mira, 'Send now');
	await dialogOf(mira).getByText(`${name} has changed while you were looking.`).waitFor();
	await review();
	await sign(mira, 'Send now');
	await done(mira);
	await lead(two);
	await review();
	await dialogOf(mira).getByText(`${name} now leads somewhere else`).waitFor();
	assert.equal(await dialogOf(mira).getByLabel('Password').count(), 0);
	assert.equal(await dialogOf(mira).locator(`[data-address=${one}]`).count(), 1);
	await mira.picture('names-changed');
	await dialogOf(mira).getByRole('checkbox').check();
	await sign(mira, 'Send now');
	await done(mira);
	log('a payment to a name notices where it leads');

	// Twenty at once, with MultiSend
	const hex = Array.from({ length: 20 }, (_, i) => `0x${(i + 1).toString(16).padStart(40, '5')}`);
	const many = async (amount) => {
		await go(mira, 'send');
		return async (asset) => {
			if (asset) {
				const select = mira.page.getByLabel('What to send');
				// Its address follows, because anybody can take the same name
				const value = await select.locator('option', { hasText: asset }).getAttribute('value');
				await select.selectOption(value);
			}
			await mira.button('Paste a list').click();
			await dialogOf(mira).getByLabel('List').fill(hex.map((to) => `${to}, ${amount}`).join('\n'));
			await mira.button('Use this list').click();
			await mira.button('Review and send').click();
			await dialogOf(mira).getByText('Check these 20 payments').waitFor();
			await sign(mira, 'Send now');
			await done(mira);
			await mira.page.getByText('20.').waitFor();
		};
	};
	await (await many('0.5'))();
	for (const to of [hex[0], hex[19]]) {
		assert.equal(BigInt(await ask('eth_getBalance', to, 'latest')), 5n * 10n ** 17n);
	}
	await go(mira, 'contracts/token');
	await mira.page.getByLabel('Name of the token').fill('Kopi');
	await mira.page.getByLabel('Symbol').fill('KOPI');
	await mira.page.getByLabel('Supply').fill('1000');
	await mira.button('Review').click();
	await sign(mira, 'Deploy now');
	await done(mira);
	await (await many('2'))(/^KOPI · Kopi · kisi\w{4}…\w{4}$/);
	const history = await mira.page.locator('main').innerText();
	assert.ok(history.includes('Paid to'), history);
	const token = await mira.page.evaluate(
		() => JSON.parse(localStorage.getItem('kisinode-settings')).contracts[0].address
	);
	await go(mira, `address?a=${token}`);
	await mira.page.getByRole('button', { name: /^Copy: 0x/ }).click();
	const tokenHex = await mira.page.evaluate(() => navigator.clipboard.readText());
	const word = (address) => address.slice(2).toLowerCase().padStart(64, '0');
	const call = async (data) => BigInt(await ask('eth_call', { to: tokenHex, data }, 'latest'));
	assert.equal(await call(`0x70a08231${word(hex[19])}`), 2n * 10n ** 18n);
	await go(mira, `address?a=${mira.address}`);
	await mira.page.getByRole('button', { name: /^Copy: 0x/ }).click();
	const miraHex = await mira.page.evaluate(() => navigator.clipboard.readText());
	const multiSend = '0x4b49534900000000000000000000000000000002';
	// Nothing is allowed afterwards
	assert.equal(await call(`0xdd62ed3e${word(miraHex)}${word(multiSend)}`), 0n);
	await go(mira, 'history');
	await mira.page.getByText('to 20 people').first().waitFor();
	log('one signature pays twenty people, with KISI and with a token');

	// The own node tells the price of a random number, at the price of gas of now
	await go(mira, 'developer/random');
	await mira.page.getByText('0.0012 KISI').waitFor();

	// A call that the network makes pays without a transaction
	await go(mira, 'developer/scheduled');
	const { page } = mira;
	await page.getByLabel('Target address or .kisi name').fill(nino.address);
	const field = page.getByLabel('First time');
	await field.evaluate((input) => (input.step = '1'));
	const soon = new Date(Date.now() + 20_000);
	await field.fill(new Date(soon - soon.getTimezoneOffset() * 60_000).toISOString().slice(0, 19));
	await page.getByLabel('KISI that go along').fill('1.25');
	await page.getByLabel('Deposit (KISI)').fill('2');
	await mira.button('Review').click();
	await sign(mira, 'Send now');
	await done(mira);
	await go(nino, 'history');
	await nino.page.getByText('Scheduled payment').waitFor({ timeout: 60_000 });
	await nino.page.getByText('+1.25 KISI').waitFor();
	await nino.picture('names-scheduled');
	await nino.page.getByRole('link', { name: 'Received' }).first().click();
	await nino.page.waitForURL('**/block?n=*');
	// Also after a restart, and on the website for phones
	await nino.page.goto(`${site}/app/history`);
	await nino.page.getByText('Scheduled payment').waitFor();
	log('a scheduled payment appears in the history, with its block');
	await context.close();
	await nino.page.context().close();
}

/** Every page of the app, with things that exist. */
const PAGES = [
	'', 'send', 'receive', 'history', 'transaction?id=ID', 'map', 'node', 'explore', 'block?n=2',
	'explore/blocks', 'explore/transactions', 'address?a=ADDRESS', 'validator',
	'settings', 'settings/phrase', 'settings/security', 'settings/contacts', 'settings/language',
	'settings/notifications', 'settings/help', 'settings/about', 'names'
];

/** What an attacker could try with the signaling room. */
async function checkRoom(site) {
	const network = 'ab'.repeat(32);
	const url = `${site.replace('http', 'ws')}/api/signal?kind=web&map=0&network=`;
	const join = (address, options) => {
		const socket = new WebSocket(address, options);
		const messages = [];
		let wake = () => {};
		socket.onmessage = ({ data }) => {
			messages.push(JSON.parse(data));
			wake();
		};
		socket.next = async () => {
			while (messages.length === 0) await new Promise((resolve) => (wake = resolve));
			return messages.shift();
		};
		socket.closed = new Promise((resolve) => (socket.onclose = ({ code }) => resolve(code)));
		return socket;
	};
	const [one, other] = [join(url + network), join(url + 'cd'.repeat(32))];
	const { id } = await one.next();
	// Networks do not see each other, not even with a known id
	assert.deepEqual((await other.next()).peers, []);
	other.send(JSON.stringify({ type: 'relay', to: id, data: 1 }));
	assert.deepEqual(await other.next(), { type: 'gone', id });

	const two = join(url + network);
	const welcome = await two.next();
	assert.deepEqual(welcome.peers, [id]);
	two.send(JSON.stringify({ type: 'relay', to: id, data: { hello: 1 }, from: 'forged' }));
	assert.deepEqual(await one.next(), { type: 'relay', from: welcome.id, data: { hello: 1 } });

	one.send('nonsense');
	assert.equal(await one.closed, 1008);
	two.send(JSON.stringify({ type: 'relay', to: id, data: 'x'.repeat(20_000) }));
	assert.equal(await two.closed, 1008);
	for (let i = 0; i < 200; i++) other.send(JSON.stringify({ type: 'find' }));
	assert.equal(await other.closed, 1008);

	const status = async (path, headers) => (await fetch(site + path, { headers })).status;
	assert.equal(await status('/api/map?network=zz'), 400);
	assert.equal(await status(`/api/other?network=${network}`), 404);
	assert.equal(await status(`/api/signal?network=${network}`), 426);
}

const errors = [];
/** How often somebody saw the countdown. */
let countdowns = 0;

/** People with wallets who pay each other, in the browser and through WebRTC. In the end all
 * validators are stopped, so the other parts have their own. */
async function checkWallets(browser, site, { genesis, rich, validators }) {
	const [{ api, url }] = validators;
	const pay = (to, amount) => cli('wallet', 'send', 'v0.kisi', to, amount, '--node', api);
	const withServer = { genesis, upgrades: [], nodes: [url], iceServers: [] };
	// Has to learn everything from other browsers
	const alone = { ...withServer, nodes: [] };
	const ani = await Person.open(browser, site, 'Ani', withServer);
	await ani.button('Create with 24 words').waitFor();
	await ani.picture('welcome');
	await ani.createWallet();
	await ani.balance('0');
	await ani.picture('home-empty');
	log('Ani has a wallet');
	pay(ani.address, '100');
	await ani.balance('100');
	log('Ani received 100 from the command line wallet');

	const budi = await Person.open(browser, site, 'Budi', alone);
	await budi.createWallet();
	await budi.page.getByText('1 connected').waitFor();
	log('Budi is connected to Ani through WebRTC only');
	validators.pop().stop();
	await ani.send(budi.address, '25.5');
	log('Ani sent 25.5 to Budi, with one validator down');
	await budi.balance('25.5');
	await budi.picture('home');
	log('Budi received it');

	// The first transaction of an account carries its public key, so it costs 0.0013
	// instead of 0.0008. Budi can only reach the validator through Ani
	await budi.send(ani.address, '0.5');
	await budi.home();
	await budi.balance('24.9987');
	log('Budi sent 0.5 back, relayed by Ani');

	await ani.checkDetails();
	log('blocks and transactions show all their details');
	await checkPasskeys(browser, site, withServer, pay);
	log('passkeys create, open, restore and lock wallets');

	// The server is gone, and so is Budi. What Ani has is on her disk
	await budi.page.context().close();
	validators.forEach((validator) => validator.stop());
	await ani.home();
	await ani.balance('74.9987');
	await ani.page.getByRole('link', { name: 'Explore' }).click();
	await ani.page.getByRole('link', { name: '3', exact: true }).waitFor();
	await ani.picture('explore');
	await ani.checkExplorer(rich);
	log('Ani still has everything after reloading without a server');

	// A new device with the same words, and Ani as the only source
	const phone = await Person.open(browser, site, 'Ani on another device', alone);
	await phone.restoreWallet(ani.words);
	assert.equal(phone.address, ani.address);
	await phone.balance('74.9987');
	log('24 words restored the wallet on another device');

	// Nobody is on the map until they agree
	const { page } = phone;
	await page.getByRole('link', { name: 'Map' }).click();
	await page.getByText('No node is on the map yet.').waitFor();
	await phone.button('Show my node').click();
	await page.getByText('Your node is on the map.').waitFor();
	await page.getByText('1 node on the map').waitFor();
	await page.getByRole('button', { name: 'Bandung, 1 node' }).waitFor();
	await phone.picture('map');
	log('the map shows one node after its owner agreed');

	// Settings that people rely on in an emergency
	await phone.checkSecurity();
	log('words, password and contacts work');
	await phone.checkOldData();
	log('data and links of older versions work');
	await phone.checkEveryPage();
	log('every page fits, in both themes and languages');

	// A second tab must not touch the same data
	const second = await page.context().newPage();
	await second.route('**/network.json', (route) => route.fulfill({ json: alone }));
	await second.goto(`${site}/app`);
	await second.getByRole('button', { name: 'Use this tab' }).click();
	await second.getByTestId('balance').getByText('74.9987').waitFor();
	await page.getByText('Kisinode is open in another tab').waitFor();
	const stored = await second.evaluate(storedChain);
	assert.ok(stored.records > 0 && stored.old === 0 && stored.matched, JSON.stringify(stored));
}

/** Every part with its usual seconds in CI, and what it has shown in the end. */
const PARTS = {
	wallets: { seconds: 46, done: 'a second tab takes over properly' },
	contracts: { seconds: 23, done: 'people create tokens and use contracts' },
	stakes: { seconds: 38, done: 'people delegate stake, earn rewards, and get their money back' },
	validator: { seconds: 58, done: 'a browser is a validator, and leaves without a trace' },
	sessions: { seconds: 11, done: 'sessions pay without a password, and only within their limits' },
	connect: { seconds: 46, done: 'websites only get what the wallet allows' },
	desktop: { seconds: 45, done: 'the website for computers works like the one for phones' },
	names: { seconds: 106, done: 'names and scheduled payments work' },
	hidden: { seconds: 12, done: 'private payments stay private' },
	landing: { seconds: 24, done: 'the landing page explains itself in both languages' },
	snapshot: { seconds: 20, done: 'devices that lack too much start with a snapshot' },
	storage: { seconds: 15, done: 'the chain survives crashes and moves over from older versions' },
	upgrade: { seconds: 4, done: 'a page that missed an upgrade asks to be loaded again' }
};
const seconds = Object.fromEntries(Object.entries(PARTS).map(([name, part]) => [name, part.seconds]));
const parts = choose(seconds, process.argv[4]);

async function main() {
	const created = cli('wallet', 'create', 'v0.kisi');
	const rich = /kisi\w{33}/.exec(created)[0];
	const others = [1, 2, 3].flatMap((n) => {
		cli('wallet', 'create', `v${n}.kisi`);
		return ['--validator', cli('wallet', 'key', `v${n}.kisi`).trim()];
	});
	cli('init', 'v0', '--wallet', 'v0.kisi', '--slot-seconds', '2', ...others);
	const json = readFileSync(join(dir, 'v0/genesis.json'), 'utf8');
	const genesis = JSON.parse(json);
	const validators = [];
	for (const n of [0, 1, 2, 3]) {
		mkdirSync(join(dir, `v${n}`), { recursive: true });
		writeFileSync(join(dir, `v${n}/genesis.json`), json);
		validators.push(await startNode(`v${n}`, validators.map(({ url }) => url)));
	}
	// Only now, or a connection between the validators might take it
	const web = await freePort();
	stopSite = await serve(web);
	log('four validators and signaling are running');

	const site = `http://localhost:${web}`;
	await checkRoom(site);
	log('the room keeps out strangers and nonsense');
	// The other parts have validators of their own
	if (!parts.includes('wallets')) validators.forEach((validator) => validator.stop());
	// Browsers hide local addresses behind names that need multicast to resolve
	const browser = await chromium.launch({ args: ['--disable-features=WebRtcHideLocalIpsWithMdns'] });
	try {
		const checks = {
			wallets: () => checkWallets(browser, site, { genesis, rich, validators }),
			contracts: () => checkContracts(browser, site),
			stakes: () => checkStakes(browser, site),
			validator: () => checkValidator(browser, site),
			sessions: () => checkSessions(browser, site),
			connect: () => checkConnect(browser, site),
			desktop: () => checkDesktop(browser, site),
			names: () => checkNames(browser, site),
			hidden: () => checkHidden(browser, site),
			landing: () => checkLanding(browser, site),
			snapshot: () => checkSnapshot(browser),
			storage: () => checkStorage(site),
			upgrade: () => checkUpgrade(browser, site, genesis)
		};
		for (const part of parts) {
			await checks[part]();
			log(PARTS[part].done);
		}
		if (parts.includes('wallets')) assert.ok(countdowns > 0, 'nobody saw a countdown');
		assert.deepEqual(errors, []);
	} finally {
		await browser.close();
	}
}

const timer = setTimeout(() => {
	console.error('timed out');
	stop(1);
}, 480_000);

function stop(code) {
	clearTimeout(timer);
	for (const child of processes) {
		child.removeAllListeners('exit');
		try {
			process.kill(-child.pid);
		} catch {
			// Already gone
		}
	}
	stopSite();
	rmSync(dir, { recursive: true, force: true, maxRetries: 5 });
	process.exit(code);
}

main().then(
	() => stop(0),
	(error) => {
		console.error(error);
		console.error('page errors:', errors);
		stop(1);
	}
);
