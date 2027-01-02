// Runs a small network with the real program, and a validator that is only managed
// through its dashboard. Needs `playwright` and a build of the node with this page.
// Usage: bun dashboard/browser.js <kisinode binary> [directory for screenshots]
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { chromium } from 'playwright';

const kisinode = resolve(process.argv[2]);
const screenshots = process.argv[3];
const env = { ...process.env, KISINODE_PASSWORD: 'only for this test' };
const dir = mkdtempSync(join(tmpdir(), 'kisi-dashboard-'));
const cli = (...args) => execFileSync(kisinode, args, { env, cwd: dir, encoding: 'utf8' });
const started = Date.now();
const log = (text) => console.log(`${((Date.now() - started) / 1000).toFixed(1).padStart(5)} s  ${text}`);
const running = new Set();

const freePort = () =>
	new Promise((done) => {
		const server = createServer().listen(0, '127.0.0.1', () => {
			const { port } = server.address();
			server.close(() => done(port));
		});
	});

function start(args, ready) {
	const child = spawn(kisinode, args, { env, cwd: dir });
	running.add(child);
	child.on('exit', () => running.delete(child));
	return new Promise((done, fail) => {
		let output = '';
		const read = (data) => {
			output += data;
			if (ready.test(output)) done({ child, output });
		};
		child.stdout.on('data', read);
		child.stderr.on('data', read);
		child.on('exit', () => fail(new Error(`it stopped:\n${output}`)));
		setTimeout(() => fail(new Error(`not ready:\n${output}`)), 20_000).unref();
	});
}

async function test(browser) {
	const [api, p2p, api2, port] = await Promise.all([freePort(), freePort(), freePort(), freePort()]);
	cli('wallet', 'create', 'first.kisi');
	cli('init', 'first', '--wallet', 'first.kisi', '--slot-seconds', '1');
	const staking = {
		period_slots: 12,
		max_validators: 4,
		min_stake: '100',
		unbonding_periods: 1,
		min_total_stake: '1000',
		min_validators: 1,
		faucet: null
	};
	mkdirSync(join(dir, 'second'));
	copyFileSync(join(dir, 'first/genesis.json'), join(dir, 'second/genesis.json'));
	for (const name of ['first', 'second']) {
		writeFileSync(join(dir, name, 'upgrades.json'), JSON.stringify([{ slot: 3, staking }]));
	}
	const address = /kisi\w{33}/.exec(cli('wallet', 'create', 'second.kisi'))[0];
	const local = `http://127.0.0.1:${api}`;
	await start(['run', 'first', '--wallet', 'first.kisi', '--listen', `127.0.0.1:${api}`, '--p2p', `127.0.0.1:${p2p}`], /API: /);
	const second = [
		'run', 'second', '--wallet', 'second.kisi', '--listen', `127.0.0.1:${api2}`,
		'--peer', `ws://127.0.0.1:${p2p}`, '--dashboard', `127.0.0.1:${port}`
	];
	// The last line that it writes, without a code
	let node = await start(second, /make a code with/);
	const code = /^ {2}(\S+)$/m.exec(cli('dashboard', 'code', 'second'))[1];
	const first = /kisi\w{33}/.exec(cli('wallet', 'show', 'first.kisi', '--node', local))[0];
	const pay = (to, amount) => cli('wallet', 'send', 'first.kisi', to, amount, '--node', local);
	// Until the rules of staking hold
	await new Promise((done) => setTimeout(done, 4_000));
	pay(address, '1.5');
	// Less than two thirds, so that later nothing is final without the second one
	cli('stake', 'delegate', 'first.kisi', '1500', first, '--node', local);

	const site = `http://localhost:${port}`;
	const context = await browser.newContext({ viewport: { width: 390, height: 844 }, locale: 'en-US', colorScheme: 'dark' });
	const page = await context.newPage();
	page.setDefaultTimeout(20_000);
	const errors = [];
	page.on('pageerror', (error) => errors.push(String(error)));
	page.on('console', (message) => {
		// Wrong codes, and the moment in which the node is restarted
		const expected = /status of (401|403|422)|ERR_CONNECTION/.test(message.text());
		if (message.type() === 'error' && !expected) errors.push(message.text());
	});
	// Nothing of the public network is needed
	const outside = new Set();
	await context.route(/kevincode\.space/, (route) => {
		outside.add(new URL(route.request().url()).pathname);
		const headers = { 'access-control-allow-origin': '*' };
		if (route.request().url().endsWith('release.json')) return route.fulfill({ headers, json: { version: '99.0.0' } });
		const hours = '-'.repeat(100) + '1'.repeat(60) + '0'.repeat(3) + '1111?';
		return route.fulfill({ headers, json: { validators: [{ address, uptime: { day: 0.9, week: 0.95, month: 0.95, hours } }] } });
	});
	const cdp = await context.newCDPSession(page);
	await cdp.send('WebAuthn.enable');
	const { authenticatorId } = await cdp.send('WebAuthn.addVirtualAuthenticator', {
		options: { protocol: 'ctap2', transport: 'internal', hasResidentKey: true, hasUserVerification: true, isUserVerified: true }
	});
	const button = (name) => page.getByRole('button', { name, exact: true });
	const dialog = page.getByRole('dialog');
	const confirm = (name) => dialog.getByRole('button', { name, exact: true }).click();
	const heading = (name, timeout = 45_000) => page.getByRole('heading', { name, exact: true }).waitFor({ timeout });
	const picture = async (name) => screenshots && (await page.screenshot({ path: join(screenshots, `${name}.png`) }));
	const done = async (kind) => {
		await dialog.waitFor({ state: 'detached' });
		await page.getByText(`${kind}: Done`).waitFor();
	};
	const open = (name) => page.getByRole('link', { name, exact: true }).click();

	await page.goto(site);
	await page.getByLabel('Login code').fill('0000');
	await button('Log in').click();
	await page.getByText('This code is wrong.').waitFor();
	await page.getByLabel('Login code').fill(code.toUpperCase().replaceAll('-', ' '));
	await button('Log in').click();
	await heading('Not a validator yet');
	await page.getByText(address).waitFor();
	await page.getByText('It has 1.5 KISI. 108.5 are missing.').waitFor();
	assert.ok(await button('Register').isDisabled());
	assert.equal((await context.cookies())[0].httpOnly, true);
	log('logged in');

	pay(address, '1500');
	await page.getByText('It has 1,501.5 KISI. That is enough.').waitFor();
	await button('Register').click();
	await page.getByLabel('Amount in KISI').fill('99');
	await dialog.getByText('At least 100 KISI.').waitFor();
	await page.getByLabel('Amount in KISI').fill('1000');
	await page.getByLabel('Commission in percent').fill('7');
	await confirm('Review');
	await dialog.getByText('1,000 KISI', { exact: true }).waitFor();
	await dialog.getByText('7%').waitFor();
	await picture('dashboard-register');
	await confirm('Register');
	await done('Register');
	await heading('Voting on every block');
	await page.getByText('Version 99.0.0 is out').waitFor();
	await picture('dashboard-votes');
	const { signers, proposer } = await (async () => {
		pay(address, '1');
		return (await fetch(`${local}/blocks/latest`)).json();
	})();
	assert.ok([...signers, proposer].includes(address), 'its vote is missing');
	log('it votes');
	// From now on, the chain goes on whatever the second one does
	cli('stake', 'delegate', 'first.kisi', '9000', first, '--node', local);

	// With a fingerprint, and nothing goes without a proof anymore
	await open('Settings');
	await button('Set up fingerprint').click();
	await page.getByLabel('Login code').fill('wrong');
	await button('Set up fingerprint').click();
	await page.getByText('The login code is wrong.').waitFor();
	// Nothing is left on the device that the node does not know
	const kept = async () => (await cdp.send('WebAuthn.getCredentials', { authenticatorId })).credentials.length;
	assert.equal(await kept(), 0);
	await page.getByLabel('Login code').fill(code);
	await button('Set up fingerprint').click();
	await page.getByText(/^Linux since/).waitFor();
	// The cookie alone is not even a login, and with the secret of the page a proof is missing
	const forged = await page.evaluate(async () => {
		const act = async (more) => {
			const headers = { 'content-type': 'application/json', ...more };
			const body = JSON.stringify({ action: { kind: 'stop' } });
			return (await fetch('/api/action', { method: 'POST', headers, body })).status;
		};
		return [await act({}), await act({ 'x-kisi-page': localStorage.getItem('x-kisi-page') })];
	});
	assert.deepEqual(forged, [401, 403]);
	await button('Log out').last().click();
	await button('Log in with fingerprint').click();
	await page.getByRole('heading', { name: 'Settings', exact: true }).waitFor();
	await open('Stake');
	await button('Add stake').click();
	await page.getByLabel('Amount in KISI').fill('100.5');
	await confirm('Review');
	await confirm('Add stake');
	await dialog.waitFor({ state: 'detached' });
	await open('Overview');
	await done('Add stake');
	log('added stake with a fingerprint');

	await open('Stake');
	await button('Withdraw').click();
	await page.getByLabel('Amount in KISI').fill('1050');
	await dialog.getByText('Less than 100 KISI of your own would be left.').waitFor();
	await page.getByLabel('Amount in KISI').fill('200');
	await confirm('Review');
	await button('Use the login code instead').click();
	await dialog.getByLabel('Login code').fill(code);
	await confirm('Withdraw');
	await dialog.waitFor({ state: 'detached' });
	await page.locator('li').getByText('200 KISI').waitFor();
	const claim = button('Claim to the wallet');
	await page.waitForFunction(() => [...document.querySelectorAll('button')].some((b) => b.textContent.includes('Claim') && !b.disabled), null, { timeout: 60_000 });
	await claim.click();
	await confirm('Claim');
	await dialog.waitFor({ state: 'detached' });
	await page.getByText(/^Nothing\. Stake that you withdraw/).waitFor();
	log('withdrew and claimed');

	await open('Overview');
	await button('Stop the validator').click();
	await confirm('Stop');
	await heading('Leaving the network');
	await heading('Stopped');
	await picture('dashboard-stopped');
	node.child.kill();
	await page.getByText('The server does not answer.').waitFor();
	node = await start(second, /Dashboard: /);
	assert.match(node.output, /was told to stop/);
	await button('Log in with fingerprint').click();
	await heading('Stopped');
	log('stays stopped after a restart');
	await button('Start the validator').click();
	await confirm('Start');
	await heading('Voting on every block');
	log('votes again');

	// Every page in every size and language
	for (const language of ['Indonesia', 'English']) {
		await page.goto(`${site}/#settings`);
		await page.getByLabel(language).click();
		for (const width of [320, 390, 768, 1280]) {
			await page.setViewportSize({ width, height: 844 });
			for (const name of ['overview', 'stake', 'week', 'server', 'settings']) {
				await page.goto(`${site}/#${name}`);
				await page.waitForTimeout(60);
				const wide = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
				assert.ok(wide <= 0, `${name} is ${wide} px too wide at ${width} in ${language}`);
				if (language === 'English' && width !== 768) await picture(`dashboard-${name}-${width}`);
			}
		}
	}
	for (const [name, ground] of [['Dark', 'rgb(0, 0, 0)'], ['Dim', 'rgb(11, 16, 32)'], ['Light', 'rgb(243, 245, 251)']]) {
		await page.getByLabel(name, { exact: true }).click();
		assert.equal(await page.evaluate(() => getComputedStyle(document.documentElement).backgroundColor), ground);
	}

	await button('Remove').click();
	await page.getByLabel('Login code').fill(code);
	await button('Remove').last().click();
	await page.getByText('Not set up for this address yet.').waitFor();

	// Another one takes the place of the one that was removed
	await button('Set up fingerprint').click();
	await page.getByLabel('Login code').fill(code);
	await button('Set up fingerprint').click();
	await page.getByText(/^Linux since/).waitFor();
	assert.equal(await kept(), 1);

	// A new code on the server ends this login
	cli('dashboard', 'code', 'second');
	await page.getByLabel('Login code').waitFor();
	assert.deepEqual([...outside].sort(), ['/api/v1/validators', '/release.json']);
	assert.deepEqual(errors, []);
}

if (screenshots) mkdirSync(screenshots, { recursive: true });
const browser = await chromium.launch();
try {
	await test(browser);
	log('all right');
} catch (error) {
	const page = browser.contexts()[0]?.pages()[0];
	if (page && screenshots) await page.screenshot({ path: join(screenshots, 'dashboard-failed.png') });
	console.error(error, page && (await page.locator('body').innerText()));
	process.exitCode = 1;
} finally {
	await browser.close();
	for (const child of running) child.kill();
	rmSync(dir, { recursive: true, force: true });
}
