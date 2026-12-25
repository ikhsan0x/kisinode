// Runs a whole network on this computer: four validators, the signaling room, and
// real browsers with a wallet each. Needs `playwright` and a finished build.
// Usage: bun tests/browsers.js <kisinode binary> [directory for screenshots] [contracts|stakes]
// The last word runs only that part.
import assert from 'node:assert/strict';
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { chromium } from 'playwright';
import { serve } from '../scripts/serve.ts';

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
		await this.page.getByLabel('Ulangi password').fill(PASSWORD);
		await this.button('Selesai').click();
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
		await this.open('setelan/keamanan');
		await this.button('Hapus wallet dari browser ini').click();
		const dialog = this.page.getByRole('dialog');
		await dialog.getByRole('textbox').fill('HAPUS');
		await dialog.getByRole('button', { name: 'Hapus wallet dari browser ini' }).click();
		await this.button('Buat wallet dengan passkey').waitFor();
	}

	async createWallet() {
		await this.button('Buat dengan 24 kata').click();
		await this.page.locator('[data-word]').first().waitFor();
		this.words = await this.page.locator('[data-word]').allTextContents();
		assert.equal(this.words.length, 24);
		await this.picture('kata');
		await this.button('Sudah saya tulis').click();
		for (let i = 1; i <= 3; i++) {
			await this.page.getByText(`Pertanyaan ${i} dari 3`).waitFor();
			const title = await this.page.getByRole('heading').textContent();
			const word = this.words[Number(/\d+/.exec(title)[0]) - 1];
			if (i === 1) {
				const wrong = this.page.locator('.options button').filter({ hasNotText: new RegExp(`^\\s*${word}\\s*$`) });
				await wrong.first().click();
				await this.page.getByText('Lihat lagi catatan Anda').waitFor();
			}
			await this.button(word).click();
		}
		await this.picture('password');
		await this.choosePassword();
		await this.readAddress();
	}

	async restoreWallet(words) {
		this.words = words;
		await this.page.getByRole('link', { name: 'Saya punya 24 kata' }).click();
		const field = this.page.getByLabel('24 kata rahasia');
		await field.fill([...words.slice(0, 23), 'zzz'].join(' '));
		await this.button('Lanjut').click();
		await this.page.getByText('Kata ke-24 tidak ada di daftar.').waitFor();
		await field.fill(words.join(' '));
		await this.button('Lanjut').click();
		await this.choosePassword();
		await this.readAddress();
	}

	async readAddress() {
		await this.page.getByRole('button', { name: /^Salin: kisi1/ }).click();
		this.address = await this.page.evaluate(() => navigator.clipboard.readText());
		assert.match(this.address, /^kisi1[a-z0-9]{38}$/);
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
		await this.open('setelan/kata');
		if (password) await this.page.getByLabel('Password').fill(password);
		await this.button('Tampilkan').click();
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

		await this.open('setelan/keamanan');
		await this.button('Ganti password').click();
		const dialog = page.getByRole('dialog');
		await dialog.getByLabel('Password sekarang').fill(PASSWORD);
		await dialog.getByRole('button', { name: 'Lanjut' }).click();
		await dialog.getByLabel('Password', { exact: true }).fill('password baru');
		await dialog.getByLabel('Ulangi password').fill('password baru');
		await dialog.getByRole('button', { name: 'Simpan' }).click();
		await page.getByText('Password baru sudah dipakai').waitFor();
		const download = page.waitForEvent('download');
		await page.getByRole('button', { name: 'Simpan cadangan terenkripsi' }).click();
		const backup = join(dir, 'backup.kisi');
		await (await download).saveAs(backup);
		// The command line wallet opens the file with the new password. It prints the
		// address, and then fails because there is no node
		const { stdout: shown } = spawnSync(kisinode, ['wallet', 'show', backup, '--node', 'http://127.0.0.1:1'], {
			env: { ...env, KISINODE_PASSWORD: 'password baru' },
			encoding: 'utf8'
		});
		assert.ok(shown.includes(this.address));

		await this.open('setelan/kontak');
		await this.button('Tambah kontak').first().click();
		await dialog.getByLabel('Nama').fill('Rina');
		await dialog.getByLabel('Alamat').fill(this.address.replace(/.$/, (c) => (c === 'q' ? 'p' : 'q')));
		await dialog.getByRole('button', { name: 'Simpan' }).click();
		await page.getByText('Alamat salah ketik').waitFor();
		await dialog.getByLabel('Alamat').fill(this.address);
		await dialog.getByRole('button', { name: 'Simpan' }).click();
		await page.getByRole('link', { name: /Rina/ }).waitFor();
	}

	/** Looks for content that is wider than the screen, on every page, and for the
	 * tabs, which have to be there everywhere. */
	async checkEveryPage() {
		const { page } = this;
		await this.open('riwayat');
		const id = /id=(\w+)/.exec(await page.locator('a[href*="transaksi?id="]').first().getAttribute('href'))[1];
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
		await this.open('riwayat');
		await page.getByText('−25,5').click();
		const main = page.locator('main');
		await main.getByText('Isi tanda tangan').waitFor();
		// The first transaction of Ani, so it carries her key
		for (const fact of ['Final', 'Kunci publik', '(nomor 1 dari 1)', 'Tip untuk pengusul', '3.8']) {
			assert.ok((await main.innerText()).includes(fact), fact);
		}
		await page.getByRole('link', { name: '2', exact: true }).click();
		await main.getByText('Root tanda tangan').waitFor();
		for (const fact of ['3 dari 4 validator', 'Untuk pengusul (70%)', 'Untuk kas komunitas (30%)', '25,5 KISI', 'Slot']) {
			assert.ok((await main.innerText()).includes(fact), fact);
		}
		// Arrows between blocks do not pile up behind the way back
		await page.getByRole('link', { name: 'Blok sebelumnya' }).click();
		await page.getByRole('heading', { name: 'Blok 1' }).waitFor();
		await page.getByRole('link', { name: 'Kembali' }).click();
		await main.getByText('Isi tanda tangan').waitFor();
	}

	/** Follows the links from the explorer. */
	async checkExplorer(validator) {
		const { page } = this;
		const tile = (label) => page.locator('main a, main li').filter({ hasText: label }).first();
		// 100 from the validator, 25.5 to Budi and 0.5 back, 10 to Citra and 1 to
		// herself
		await page.getByText('5 dalam 30 menit').waitFor();
		assert.match(await tile('Median harga gas').innerText(), /1,1 Gwei/);
		await tile('Validator').click();
		await page.getByText('Gilirannya sekarang').waitFor();
		const text = await page.locator('main').innerText();
		assert.ok(text.includes('Lebih dari 2/3 suara mengesahkan blok'), text);
		const made = [...text.matchAll(/Blok dibuat\s*(\d+)/g)].map(([, count]) => Number(count));
		assert.equal(made.length, 4);
		assert.equal(made.reduce((sum, count) => sum + count, 0), 5);
		await page.locator(`a[href$='${validator}']`).click();
		await page.locator(`[data-address=${validator}]`).waitFor();
		// Sent 100 and 10, and earned most of the fees
		await page.getByText('100 KISI').waitFor();
		await page.getByRole('link', { name: 'Validator' }).waitFor();
		await this.open('jelajah');
		const search = page.getByRole('searchbox');
		await search.fill(this.address);
		await search.press('Enter');
		await page.locator(`[data-address=${this.address}]`).waitFor();
		assert.equal(await page.locator('.row .main').count(), 3);
		await this.open('jelajah');
		await search.fill('kisi1salah');
		await search.press('Enter');
		await page.getByText('Tidak ditemukan').waitFor();
		await this.home();
	}

	async send(to, amount) {
		const { page } = this;
		await page.getByRole('link', { name: 'Kirim', exact: true }).click();
		await page.getByLabel('Ke', { exact: true }).fill(to);
		for (const key of amount) await this.button(key).click();
		await this.picture('kirim');
		await this.button('Tinjau').click();
		const password = page.getByRole('dialog').getByLabel('Password');
		await password.fill('salah semua');
		await this.button('Kirim sekarang').click();
		await page.getByText('Password salah.').waitFor();
		await password.fill(PASSWORD);
		await this.picture('tinjau');
		await this.button('Kirim sekarang').click();
		await this.included();
		await this.picture('transaksi');
	}
}

/** Starts a server in this folder, whose wallet has the same name. */
async function startNode(name, peers) {
	const [api, p2p] = [await freePort(), await freePort()];
	const addresses = ['--listen', `127.0.0.1:${api}`, '--p2p', `127.0.0.1:${p2p}`];
	const args = ['run', name, '--wallet', `${name}.kisi`, ...addresses];
	peers.forEach((peer) => args.push('--peer', peer));
	const child = await start(kisinode, args, /P2P: /, { cwd: dir });
	const stop = () => {
		child.removeAllListeners('exit');
		process.kill(-child.pid);
	};
	return { api: `http://127.0.0.1:${api}`, url: `ws://127.0.0.1:${p2p}`, stop };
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
	await eko.page.getByText('Jaringan sudah memakai versi baru').waitFor();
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
	const network = { genesis, upgrades, nodes: [url], iceServers: [] };
	const [fani, gita] = await Promise.all(
		['Fani', 'Gita'].map((name) => Person.open(browser, site, name, network))
	);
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
		await fani.picture('kontrak-tinjau');
		await dialog.getByRole('button', { name: text }).click();
		await page.locator('[data-included=true]').waitFor();
	};

	await page.getByRole('link', { name: 'Kontrak' }).click();
	await fani.picture('kontrak');
	await page.getByRole('link', { name: 'Buat token' }).click();
	await page.getByLabel('Nama token').fill('Kopi Susu');
	await page.getByLabel('Simbol').fill('KOPI');
	await page.getByLabel('Jumlah').fill('1.000');
	await fani.picture('kontrak-token');
	await fani.button('Tinjau').click();
	await confirm('Pasang sekarang');
	await page.getByText('1.000 KOPI').waitFor();
	await fani.picture('kontrak-transaksi');
	await page.getByRole('link', { name: 'Pakai kontrak ini' }).click();
	await page.getByRole('heading', { name: 'Kopi Susu' }).waitFor();
	await main.getByText(`1${'0'.repeat(21)}`, { exact: true }).waitFor();
	await page.getByText('balanceOf', { exact: true }).click();
	await page.getByLabel(/^account/).fill(fani.address);
	await main.locator('details[open]').getByRole('button', { name: 'Baca' }).click();
	assert.equal(await main.locator('details[open] [role=status]').innerText(), `1${'0'.repeat(21)}`);
	await fani.picture('kontrak-pakai');

	// A payment in the new token, with the address of Gita in the other format
	await fani.home();
	const tokens = 'main a[href*="/app/token?a="]';
	assert.match(await page.locator(tokens).innerText(), /Kopi Susu\s+1\.000 KOPI/);
	await page.locator(tokens).click();
	await gita.page.getByRole('link', { name: 'Terima' }).click();
	await gita.page.getByRole('button', { name: /^Salin: 0x/ }).click();
	const hex = await gita.page.evaluate(() => navigator.clipboard.readText());
	assert.match(hex, /^0x[0-9a-fA-F]{40}$/);
	await page.getByLabel('Ke', { exact: true }).fill(hex);
	await page.getByLabel('Jumlah (KOPI)').fill('5000');
	await fani.button('Tinjau').click();
	await page.getByText('Saldo KOPI tidak cukup.').waitFor();
	await page.getByLabel('Jumlah (KOPI)').fill('250,5');
	await fani.button('Tinjau').click();
	await dialog.locator(`[data-address=${gita.address}]`).waitFor();
	await confirm('Kirim sekarang');
	await fani.picture('kontrak-kirim-token');
	await gita.home();
	await gita.page.locator(tokens).waitFor();
	assert.match(await gita.page.locator('main').innerText(), /Token Anda[^]*250,5 KOPI[^]*\+250,5 KOPI/);
	await gita.picture('kontrak-beranda');

	await fani.open('kontrak/pasang');
	await page.getByLabel('Berkas kontrak').setInputFiles(PROBE);
	await fani.picture('kontrak-pasang');
	await fani.button('Tinjau').click();
	await confirm('Pasang sekarang');
	await page.getByRole('link', { name: 'Pakai kontrak ini' }).click();
	await page.getByRole('heading', { name: 'Probe' }).waitFor();
	const use = async (name, ...values) => {
		const item = main.locator('details').filter({ has: page.getByText(name, { exact: true }) });
		await item.locator('summary').click();
		const fields = item.locator('input');
		for (const [i, value] of values.entries()) await fields.nth(i).fill(value);
		await item.getByRole('button').click();
		return item;
	};
	const deposit = await use('deposit', '0,5');
	await dialog.getByText('Kontrak menolak: send exactly 1 KISI').waitFor();
	await fani.picture('kontrak-menolak');
	await page.keyboard.press('Escape');
	await deposit.locator('input').fill('1');
	await deposit.getByRole('button').click();
	await confirm('Jalankan');
	await page.goBack();
	// 0.001 for each of five transactions at most
	const read = await use('deposits', fani.address);
	await read.getByText(`1${'0'.repeat(18)}`).waitFor();
	await use('fail', '3');
	await dialog.getByText('Kontrak menolak: TooLow(wanted: 5, given: 3)').waitFor();
	await page.keyboard.press('Escape');
	// Has no values to fill in, so the answer is already there
	await main.getByText(/chain: 5474/).waitFor();
	const store = await use('store', '7', 'x');
	await store.getByText('Ada isian yang tidak cocok').waitFor();
	await store.locator('input').nth(1).fill('42');
	await store.getByRole('button').click();
	await confirm('Jalankan');
	await main.getByText('Stored', { exact: true }).waitFor();
	assert.match(await main.innerText(), /store[^]*Event[^]*key 7[^]*value 42/);
	await fani.picture('kontrak-event');
	const id = new URL(page.url()).searchParams.get('id');
	await fani.open('kontrak');
	const link = page.getByRole('link', { name: /^Probe/ });
	const probe = new URL(await link.getAttribute('href'), page.url()).searchParams.get('a');
	const token = page.getByRole('link', { name: /^Kopi Susu/ });
	const kopi = new URL(await token.getAttribute('href'), page.url()).searchParams.get('a');
	const pages = ['kontrak/token', 'kontrak/pasang', '', 'riwayat', 'jelajah', 'jelajah/transaksi', `transaksi?id=${id}`, `alamat?a=${kopi}`];
	await fani.checkLayout([...pages, `kontrak/pakai?a=${probe}`, `token?a=${kopi}`, 'kontrak'], 'kontrak');
	await Promise.all([fani, gita].map((person) => person.page.context().close()));
}

/** Delegates to two validators, earns something, and takes a part back. A period only
 * takes 8 seconds. */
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
	const operator = /kisi1\w+/.exec(cli('wallet', 'create', 'stake2.kisi'))[0];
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
	const free = page.getByRole('link', { name: 'Dapatkan KISI gratis' });
	assert.equal(await free.getAttribute('href'), `https://faucet.example.com?a=${hana.address}&l=id`);
	await hana.picture('stake-kosong');
	const pay = (to, amount) => cli('wallet', 'send', 'v0.kisi', to, amount, '--node', api);
	pay(operator, '1000');
	pay(hana.address, '5000');
	cli('stake', 'daftar', 'stake2.kisi', '100', '--komisi', '10', '--node', api);
	await hana.balance('5.000');

	const dialog = page.getByRole('dialog');
	const main = page.locator('main');
	const confirm = async (text) => {
		await dialog.getByLabel('Password').fill(PASSWORD);
		await dialog.getByRole('button', { name: text, exact: true }).click();
		await page.locator('[data-included=true]').waitFor();
	};
	await page.getByRole('link', { name: /Titipkan KISI dan ikut/ }).click();
	await page.getByText('Reward dimulai setelah minimal 4 validator').waitFor();
	await hana.picture('stake-awal');
	await page.getByRole('link', { name: 'Titipkan', exact: true }).click();
	const amount = page.getByLabel('Jumlah', { exact: true });
	await amount.fill('1');
	await page.getByText('Setiap validator harus mendapat minimal 1 KISI.').waitFor();
	await amount.fill('9000');
	await page.getByText(/^Paling banyak 4\.999,\d+ KISI/).waitFor();
	assert.ok(await hana.button('Tinjau').isDisabled());
	await amount.fill('3000,5');
	assert.equal(await main.getByText('1.500,25').count(), 2);
	await hana.picture('stake-titip');
	await hana.button('Tinjau').click();
	await dialog.getByText('2 validator, sama besar').waitFor();
	await hana.picture('stake-tinjau');
	await confirm('Titipkan sekarang');
	assert.match(await main.innerText(), /Titipkan stake\s+3\.000,5 KISI/);
	await hana.picture('stake-transaksi');
	const id = new URL(page.url()).searchParams.get('id');

	// Everybody checks in, the validators are elected, and the first rewards come
	await hana.home();
	await hana.balance(/^1\.999,498\d$/);
	await page.getByRole('link', { name: /^Stake/ }).click();
	await page.getByText(/^Sekitar .* KISI per hari saat ini$/).waitFor({ timeout: 40_000 });
	await page.waitForFunction(() => {
		const text = document.querySelector('[data-testid=delegated]').textContent;
		return Number(text.replace(/[^\d,]/g, '').replace(',', '.')) > 3001;
	}, null, { timeout: 40_000 });
	await hana.picture('stake-reward');

	// A part comes back after the next period
	await main.getByRole('button', { name: /KISI/ }).first().click();
	await dialog.getByLabel(/^Jumlah/).fill('200');
	await hana.picture('stake-tarik');
	await confirm('Tarik');
	await page.getByText('Tarik stake').first().waitFor();
	await hana.open('stake');
	await page.getByText('Sedang ditarik').waitFor();
	await hana.picture('stake-menunggu');
	await hana.button('Ambil 200 KISI').click({ timeout: 40_000 });
	await confirm('Ambil sekarang');
	assert.match(await main.innerText(), /Ambil stake\s+200 KISI/);
	await hana.home();
	await hana.balance(/^2\.199,49\d+$/);

	await hana.open('validator');
	await page.getByText('Lebih dari 2/3 suara mengesahkan blok').waitFor();
	assert.match(await main.innerText(), /Suara\s+\d+(,\d+)?%[^]*Komisi\s+(0|10)%/);
	await hana.checkLayout(['stake', 'stake/titip', 'validator', 'riwayat', 'jelajah/transaksi', `transaksi?id=${id}`, `alamat?a=${operator}`, ''], 'stake');
	await page.context().close();
}

/** A wallet that lives in a passkey, and one that is only locked with it. */
async function checkPasskeys(browser, site, network, pay) {
	const citra = await Person.open(browser, site, 'Citra', network);
	const { page } = citra;
	const dialog = page.getByRole('dialog');
	const removeOld = await citra.addAuthenticator(false);
	await citra.button('Buat wallet dengan passkey').click();
	await page.getByText('Penyimpan passkey ini belum mendukung wallet').waitFor();
	await removeOld();

	await citra.addAuthenticator(true);
	await citra.picture('mulai-passkey');
	await citra.button('Buat wallet dengan passkey').click();
	await page.getByTestId('balance').waitFor();
	await page.getByText('Tulis juga 24 kata Anda').waitFor();
	await citra.picture('beranda-passkey');
	await citra.readAddress();
	const { address } = citra;
	pay(address, '10');
	await citra.balance('10');

	// Sending needs no password
	await page.getByRole('link', { name: 'Kirim', exact: true }).click();
	await page.getByLabel('Ke', { exact: true }).fill(address);
	await citra.button('1').click();
	await citra.button('Tinjau').click();
	assert.equal(await dialog.getByLabel('Password').count(), 0);
	await citra.button('Kirim sekarang').click();
	await citra.included();

	await citra.open('setelan/kata');
	await citra.button('Tampilkan').click();
	await page.locator('[data-word]').first().waitFor();
	const words = await page.locator('[data-word]').allTextContents();
	await citra.home();
	await page.getByTestId('balance').waitFor();
	assert.equal(await page.getByText('Tulis juga 24 kata Anda').count(), 0);

	// As on a new device that has the same passkeys
	await citra.deleteWallet();
	await citra.button('Masuk dengan passkey').click();
	await citra.balance('9,9987');
	await citra.readAddress();
	assert.equal(citra.address, address);

	// A backup file and the way back need a password
	await citra.open('setelan/keamanan');
	await page.getByText('Wallet ikut tersimpan di penyimpan passkey Anda').waitFor();
	await citra.picture('keamanan-passkey');
	await page.getByRole('button', { name: 'Simpan cadangan terenkripsi' }).click();
	await dialog.getByLabel('Password', { exact: true }).fill('untuk berkas');
	await dialog.getByLabel('Ulangi password').fill('untuk berkas');
	const download = page.waitForEvent('download');
	await dialog.getByRole('button', { name: 'Simpan' }).click();
	const backup = join(dir, 'passkey.kisi');
	await (await download).saveAs(backup);
	const { stdout: shown } = spawnSync(kisinode, ['wallet', 'show', backup, '--node', 'http://127.0.0.1:1'], {
		env: { ...env, KISINODE_PASSWORD: 'untuk berkas' },
		encoding: 'utf8'
	});
	assert.ok(shown.includes(address));
	await page.getByRole('button', { name: 'Kembali ke password' }).click();
	await dialog.getByLabel('Password', { exact: true }).fill(PASSWORD);
	await dialog.getByLabel('Ulangi password').fill(PASSWORD);
	await dialog.getByRole('button', { name: 'Simpan' }).click();
	await page.getByText('Password baru sudah dipakai').waitFor();
	citra.words = words;
	await citra.showWords(PASSWORD);
	await page.context().close();

	// These words are older than the passkey, so it can only open them here
	const dewi = await Person.open(browser, site, 'Dewi', network);
	await dewi.addAuthenticator(true);
	await dewi.createWallet();
	await dewi.open('setelan/keamanan');
	const use = dewi.page.getByRole('button', { name: /^Pakai passkey/ });
	await use.click();
	const question = dewi.page.getByRole('dialog');
	await question.getByLabel('Password sekarang').fill('bukan ini');
	await question.getByRole('button', { name: 'Lanjut' }).click();
	await question.getByText('Password salah.').waitFor();
	await question.getByLabel('Password sekarang').fill(PASSWORD);
	await question.getByRole('button', { name: 'Lanjut' }).click();
	await question.getByRole('button', { name: 'Buat passkey' }).click();
	await dewi.page.getByText('Hanya membuka wallet di browser ini').waitFor();
	await dewi.showWords();
	await dewi.deleteWallet();
	await dewi.button('Masuk dengan passkey').click();
	await dewi.page.getByText('Passkey ini hanya membuka wallet di perangkat asalnya').waitFor();
	await dewi.page.context().close();
}

/** Every page of the app, with things that exist. */
const PAGES = [
	'', 'kirim', 'terima', 'riwayat', 'transaksi?id=ID', 'peta', 'node', 'jelajah', 'blok?n=2',
	'jelajah/blok', 'jelajah/transaksi', 'alamat?a=ADDRESS', 'validator',
	'setelan', 'setelan/kata', 'setelan/keamanan', 'setelan/kontak', 'setelan/bahasa',
	'setelan/notifikasi', 'setelan/bantuan', 'setelan/tentang'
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

async function main() {
	const created = cli('wallet', 'create', 'v0.kisi');
	const rich = /kisi1\w+/.exec(created)[0];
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

	const [{ api, url }] = validators;
	const pay = (to, amount) => cli('wallet', 'send', 'v0.kisi', to, amount, '--node', api);
	const site = `http://localhost:${web}`;
	const withServer = { genesis, upgrades: [], nodes: [url], iceServers: [] };
	await checkRoom(site);
	log('the room keeps out strangers and nonsense');
	// Has to learn everything from other browsers
	const alone = { ...withServer, nodes: [] };
	// Browsers hide local addresses behind names that need multicast to resolve
	const browser = await chromium.launch({ args: ['--disable-features=WebRtcHideLocalIpsWithMdns'] });
	try {
		if (process.argv[4] === 'contracts') return await checkContracts(browser, site);
		if (process.argv[4] === 'stakes') return await checkStakes(browser, site);
		const ani = await Person.open(browser, site, 'Ani', withServer);
		await ani.button('Buat dengan 24 kata').waitFor();
		await ani.picture('mulai');
		await ani.createWallet();
		await ani.balance('0');
		await ani.picture('beranda-kosong');
		log('Ani has a wallet');
		pay(ani.address, '100');
		await ani.balance('100');
		log('Ani received 100 from the command line wallet');

		const budi = await Person.open(browser, site, 'Budi', alone);
		await budi.createWallet();
		await budi.page.getByText('1 terhubung').waitFor();
		log('Budi is connected to Ani through WebRTC only');
		validators.pop().stop();
		await ani.send(budi.address, '25,5');
		log('Ani sent 25.5 to Budi, with one validator down');
		await budi.balance('25,5');
		await budi.picture('beranda');
		log('Budi received it');

		// The first transaction of an account carries its public key, so it costs 0.0013
		// instead of 0.0008. Budi can only reach the validator through Ani
		await budi.send(ani.address, '0,5');
		await budi.home();
		await budi.balance('24,9987');
		log('Budi sent 0.5 back, relayed by Ani');

		await ani.checkDetails();
		log('blocks and transactions show all their details');
		await checkPasskeys(browser, site, withServer, pay);
		log('passkeys create, open, restore and lock wallets');

		// The server is gone, and so is Budi. What Ani has is on her disk
		await budi.page.context().close();
		validators.forEach((validator) => validator.stop());
		await ani.home();
		await ani.balance('74,9987');
		await ani.page.getByRole('link', { name: 'Jelajah' }).click();
		await ani.page.getByRole('link', { name: '3', exact: true }).waitFor();
		await ani.picture('jelajah');
		await ani.checkExplorer(rich);
		log('Ani still has everything after reloading without a server');

		// A new device with the same words, and Ani as the only source
		const phone = await Person.open(browser, site, 'Ani on another device', alone);
		await phone.restoreWallet(ani.words);
		assert.equal(phone.address, ani.address);
		await phone.balance('74,9987');
		log('24 words restored the wallet on another device');

		// Nobody is on the map until they agree
		const { page } = phone;
		await page.getByRole('link', { name: 'Peta' }).click();
		await page.getByText('Belum ada node yang tampil di peta.').waitFor();
		await phone.button('Tampilkan node saya').click();
		await page.getByText('Node Anda ikut tampil.').waitFor();
		await page.getByText('1 node di peta').waitFor();
		await page.getByRole('button', { name: 'Bandung, 1 node' }).waitFor();
		await phone.picture('peta');
		log('the map shows one node after its owner agreed');

		// Settings that people rely on in an emergency
		await phone.checkSecurity();
		log('words, password and contacts work');
		await phone.checkEveryPage();
		log('every page fits, in both themes and languages');

		// A second tab must not touch the same data
		const second = await page.context().newPage();
		await second.route('**/network.json', (route) => route.fulfill({ json: alone }));
		await second.goto(`${site}/app`);
		await second.getByRole('button', { name: 'Pakai di tab ini' }).click();
		await second.getByTestId('balance').getByText('74,9987').waitFor();
		await page.getByText('Kisinode terbuka di tab lain').waitFor();
		log('a second tab takes over properly');

		await checkContracts(browser, site);
		log('people create tokens and use contracts');

		await checkStakes(browser, site);
		log('people delegate stake, earn rewards, and get their money back');

		await checkUpgrade(browser, site, genesis);
		log('a page that missed an upgrade asks to be loaded again');

		assert.ok(countdowns > 0, 'nobody saw a countdown');
		assert.deepEqual(errors, []);
	} finally {
		await browser.close();
	}
}

const timer = setTimeout(() => {
	console.error('timed out');
	stop(1);
}, 240_000);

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
