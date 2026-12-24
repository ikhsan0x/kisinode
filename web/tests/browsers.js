// Runs a whole network on this computer: a validator, the signaling room, and
// real browsers with a wallet each. Needs `playwright` and a finished build.
// Usage: bun tests/browsers.js <kisinode binary> [directory for screenshots]
import assert from 'node:assert/strict';
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { chromium } from 'playwright';
import { serve } from '../scripts/serve.ts';

const kisinode = resolve(process.argv[2]);
const screenshots = process.argv[3];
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

	async createWallet() {
		await this.button('Buat wallet').click();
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

	async checkSecurity() {
		const { page } = this;
		await this.open('setelan/kata');
		await page.getByLabel('Password').fill(PASSWORD);
		await this.button('Tampilkan').click();
		await page.locator('[data-word]').first().waitFor();
		assert.deepEqual(await page.locator('[data-word]').allTextContents(), this.words);

		await this.open('setelan/keamanan');
		await this.button('Ganti password').click();
		const dialog = page.getByRole('dialog');
		await dialog.getByLabel('Password sekarang').fill(PASSWORD);
		await dialog.getByLabel('Password', { exact: true }).fill('password baru');
		await dialog.getByLabel('Ulangi password').fill('password baru');
		await dialog.getByRole('button', { name: 'Simpan' }).click();
		await page.getByText('Password sudah diganti').waitFor();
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

	/** Looks for content that is wider than the screen, on every page. */
	async checkEveryPage() {
		const { page } = this;
		await this.open('riwayat');
		const id = /id=(\w+)/.exec(await page.locator('a[href*="transaksi?id="]').first().getAttribute('href'))[1];
		for (const [name, change] of [
			['gelap', {}],
			['terang', { theme: 'light', language: 'en', decimal: '.' }]
		]) {
			await page.evaluate((change) => {
				const stored = JSON.parse(localStorage.getItem('kisinode-settings') ?? '{}');
				localStorage.setItem('kisinode-settings', JSON.stringify({ ...stored, ...change }));
			}, change);
			for (const path of PAGES) {
				await this.open(path.replace('ID', id).replace('ADDRESS', this.address));
				await page.locator('main').waitFor();
				await page.waitForTimeout(150);
				const wide = await page.evaluate(() =>
					[...document.querySelectorAll('body *')]
						.filter((element) => !element.closest('.scroller') && element.getBoundingClientRect().right > innerWidth + 1)
						.map((element) => element.outerHTML.slice(0, 120))
				);
				assert.deepEqual(wide, [], path);
				await this.picture(`${name}-${path.replace(/\W.*?(\w*)$/, '-$1') || 'beranda'}`);
			}
		}
		await page.evaluate(() => localStorage.removeItem('kisinode-settings'));
		await this.home();
	}

	/** Follows the links from the explorer. `validator` made all the blocks. */
	async checkExplorer(validator) {
		const { page } = this;
		const tile = (label) => page.locator('main a, main li').filter({ hasText: label }).first();
		// 100 from the validator, 25.5 to Budi and 0.5 back
		await page.getByText('3 dalam 30 menit').waitFor();
		assert.match(await tile('Median harga gas').innerText(), /1,1 Gwei/);
		await tile('Validator').click();
		await page.getByText('Gilirannya sekarang').waitFor();
		assert.match(await page.locator('main').innerText(), /Blok dibuat\s*3 \(100%\)/);
		await page.locator(`a[href$='${validator}']`).click();
		await page.locator(`[data-address=${validator}]`).waitFor();
		// Sent 100 and earned most of the fees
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
		await page.locator('[data-included=true]').waitFor();
		await this.picture('transaksi');
	}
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

async function main() {
	const [api, p2p, web] = [await freePort(), await freePort(), await freePort()];
	const created = cli('wallet', 'create', 'validator.kisi');
	const rich = /kisi1\w+/.exec(created)[0];
	cli('init', 'net', '--wallet', 'validator.kisi', '--slot-seconds', '2');
	const genesis = JSON.parse(readFileSync(join(dir, 'net/genesis.json'), 'utf8'));
	const run = ['run', 'net', '--wallet', 'validator.kisi', '--listen', `127.0.0.1:${api}`, '--p2p', `127.0.0.1:${p2p}`];
	const [server] = await Promise.all([
		start(kisinode, run, /P2P: /, { cwd: dir }),
		serve(web).then((stop) => (stopSite = stop))
	]);
	log('server and signaling are running');

	const pay = (to, amount) => cli('wallet', 'send', 'validator.kisi', to, amount, '--node', `http://127.0.0.1:${api}`);
	const site = `http://localhost:${web}`;
	const withServer = { genesis, nodes: [`ws://127.0.0.1:${p2p}`], iceServers: [] };
	await checkRoom(site);
	log('the room keeps out strangers and nonsense');
	// Has to learn everything from other browsers
	const alone = { genesis, nodes: [], iceServers: [] };
	// Browsers hide local addresses behind names that need multicast to resolve
	const browser = await chromium.launch({ args: ['--disable-features=WebRtcHideLocalIpsWithMdns'] });
	try {
		const ani = await Person.open(browser, site, 'Ani', withServer);
		await ani.button('Buat wallet').waitFor();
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
		await ani.send(budi.address, '25,5');
		log('Ani sent 25.5 to Budi');
		await budi.balance('25,5');
		await budi.picture('beranda');
		log('Budi received it');

		// The first transaction of an account carries its public key, so it costs 0.0013
		// instead of 0.0008. Budi can only reach the validator through Ani
		await budi.send(ani.address, '0,5');
		await budi.home();
		await budi.balance('24,9987');
		log('Budi sent 0.5 back, relayed by Ani');

		// The server is gone, and so is Budi. What Ani has is on her disk
		await budi.page.context().close();
		server.removeAllListeners('exit');
		process.kill(-server.pid);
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

		assert.deepEqual(errors, []);
	} finally {
		await browser.close();
	}
}

const timer = setTimeout(() => {
	console.error('timed out');
	stop(1);
}, 150_000);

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
