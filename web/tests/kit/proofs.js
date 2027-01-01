// Proofs: issuing, checking without a wallet, taking back, and that nothing secret leaves
// the browser.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { concat, encodeAbiParameters, encodeFunctionData, hexToBytes, keccak256, parseAbi, sha256, stringToBytes, stringToHex } from 'viem';

const ABI = parseAbi([
	'function isValid(address issuer, bytes32 topic, address subject, bytes32 content) view returns (bool)'
]);
const NOBODY = `0x${'0'.repeat(40)}`;
/** `KisiNames`, see `web/src/lib/system.ts`. */
const NAMES = 'kisi7s5X814zEANY2QViXHLhMQWaF4ZcQnrz9';
const BASE58 = '123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz';

/** What is in a link, read as kips/kip-18.md describes it. */
function decode(link) {
	const fragment = new URL(link).hash.slice(2);
	const bytes = Buffer.from(fragment, 'base64url');
	let at = 0;
	const take = (length) => bytes.subarray(at, (at += length));
	const hex = (length) => `0x${take(length).toString('hex')}`;
	const text = () => take(take(2).readUInt16BE()).toString();
	const flags = take(1)[0];
	const claim = { fragment, issuer: hex(20), secret: hex(16) };
	if (flags & 1) claim.subject = hex(20);
	claim.topic = text();
	if (flags & 2) Object.assign(claim, { print: hex(32), file: text() });
	else claim.text = text();
	claim.content = keccak256(concat([claim.print ?? sha256(stringToBytes(claim.text)), claim.secret]));
	return claim;
}

const linkFor = (page, { issuer, secret, topic, text }) => {
	const part = (value) => {
		const bytes = stringToBytes(value);
		return Uint8Array.of(bytes.length >> 8, bytes.length & 255, ...bytes);
	};
	const body = concat([Uint8Array.of(0), hexToBytes(issuer), hexToBytes(secret), part(topic), part(text)]);
	return `${page}#1${Buffer.from(concat([body, keccak256(body, 'bytes').slice(0, 4)])).toString('base64url')}`;
};

/** The 20 bytes of a `kisi…` address, without its checksum. */
const hexOf = (address) => {
	let number = 0n;
	for (const digit of address.slice(4)) number = number * 58n + BigInt(BASE58.indexOf(digit));
	return `0x${(number >> 32n).toString(16).padStart(40, '0')}`;
};

const written = (secret) => {
	let number = BigInt(secret);
	let text = '';
	for (let i = 0; i < 22; i++, number /= 58n) text = BASE58[Number(number % 58n)] + text;
	return text;
};

export default async function (test, log) {
	const { Person, ask, kit, site, cli, api } = test;

	const valid = async ({ issuer, topic, subject = NOBODY, content }) => {
		const data = encodeFunctionData({ abi: ABI, functionName: 'isValid', args: [issuer, keccak256(stringToBytes(topic)), subject, content] });
		return BigInt(await ask('eth_call', { to: kit.proofs, data }, 'latest')) === 1n;
	};

	const guru = await Person.create('Guru');
	const dewi = await Person.create('Dewi', { kisi: '0', wide: true });
	log('two people');

	/** Changes what this browser remembers, and loads the page again. */
	const remember = async (page, change) => {
		await page.evaluate((change) => {
			const stored = JSON.parse(localStorage.getItem('kisinode-settings') ?? '{}');
			localStorage.setItem('kisinode-settings', JSON.stringify({ version: 2, ...stored, ...change }));
		}, change);
		await page.reload();
	};
	await remember(guru.page, { contacts: [{ name: 'Dewi Lestari', address: dewi.address }] });

	const g = guru.page;
	const shown = (page, text) => page.getByText(text, { exact: true }).first().waitFor();

	/** Fills in the form for one proof, signs, and gives the link. */
	async function issue({ topic, text, file, to }) {
		await guru.go('proofs/issue');
		await g.getByLabel('What do you confirm').fill(topic);
		if (file) {
			await guru.button('A document').click();
			await g.locator('input[type=file]').setInputFiles(file);
			await g.getByTestId('print').waitFor();
		} else {
			await g.getByLabel('Text', { exact: true }).fill(text);
		}
		if (to) {
			await g.getByLabel('For whom').fill(to);
			await g.getByLabel('For whom').press('Enter');
			await g.locator('[data-address]').first().waitFor();
		}
		await guru.button('Review').click();
		await guru.sign('Issue now');
		await shown(g, 'The proof counts');
		return g.getByTestId('proof-link').textContent();
	}

	await guru.go('proofs/issue');
	await g.getByLabel('What do you confirm').waitFor();
	await guru.picture('proof-issue-phone');
	const topic = 'Certificate of graduation 2027';
	await g.getByLabel('What do you confirm').fill(`Dewi Lestari, ${topic}`);
	await g.getByLabel('For whom').fill('Dewi Lestari');
	await g.getByLabel('For whom').press('Enter');
	await g.getByText('This looks like a name').waitFor();
	assert.ok(await guru.button('Review').isDisabled());
	await guru.picture('proof-issue-name');

	const text = 'Dewi Lestari has passed on June 4, 2027';
	const textLink = await issue({ topic, text, to: 'Dewi Lestari' });
	await guru.picture('proof-done');
	const one = decode(textLink);
	assert.equal(one.text, text);
	assert.ok(await valid(one), 'the node does not know the proof');
	log(`a text, in a link of ${textLink.length} characters`);

	const document = { name: 'ijazah-dewi.pdf', mimeType: 'application/pdf', buffer: Buffer.alloc(6_000_000, 'ijazah ') };
	const fileLink = await issue({ topic: 'Diploma', file: document });
	const two = decode(fileLink);
	assert.equal(two.print, sha256(document.buffer));
	assert.ok(await valid(two));
	log('a file');

	// Somebody without a wallet. Everything that leaves this browser is recorded
	const visitor = await test.browser.newContext({ viewport: { width: 360, height: 780 } });
	await test.prepare(visitor, 'visitor');
	const sent = [];
	visitor.on('request', (request) => {
		sent.push(request.url() + JSON.stringify(request.headers()) + (request.postData() ?? ''));
	});
	const v = await visitor.newPage();
	v.setDefaultTimeout(20_000);
	const sockets = [];
	v.on('websocket', (socket) => sockets.push(socket.url()));
	const visit = async (link) => {
		await v.goto('about:blank');
		await v.goto(link);
	};
	const picture = (name) => new Person('visitor', v).picture(name);
	const result = () => v.locator('[data-result]').first().getAttribute('data-result');

	await visit(`${site}/proof`);
	await shown(v, 'No wallet and no registration needed. Checking is free.');
	await picture('public-empty');
	await visit(textLink);
	await shown(v, 'This proof counts');
	assert.equal(await result(), 'unsure', 'a stranger must not get a green check');
	await shown(v, 'From somebody you do not know');
	assert.ok(!(await v.getByLabel('Secret code').isVisible()), 'the form stays below the answer');
	await v.getByText(/This page has asked rpc\.kevincode\.space/).waitFor();
	await shown(v, text);
	await picture('public-stranger');

	await remember(v, { contacts: [{ name: 'SMK Harapan Jaya', address: guru.address }] });
	await shown(v, 'SMK Harapan Jaya has confirmed exactly this.');
	assert.equal(await result(), 'good');
	await picture('public-counts');
	log('a stranger, and then a contact');

	await visit(fileLink);
	await shown(v, 'This proof counts');
	await v.locator('input[type=file]').first().setInputFiles(document);
	await shown(v, 'ijazah-dewi.pdf is exactly this document');
	await picture('public-same');
	const changed = Buffer.from(document.buffer);
	changed[changed.length - 1] ^= 1;
	await v.locator('input[type=file]').first().setInputFiles({ ...document, name: 'ijazah-dewi-2.pdf', buffer: changed });
	await shown(v, 'ijazah-dewi-2.pdf is a different document');
	assert.equal(await v.locator('[data-result]').nth(1).getAttribute('data-result'), 'bad');
	await picture('public-differs');
	log('the same and a changed file');

	// Typed by hand
	await visit(`${site}/proof`);
	await v.getByRole('button', { name: 'Type it' }).click();
	await v.getByLabel('Text', { exact: true }).fill(text);
	await v.getByLabel('Who has confirmed it').fill(guru.address);
	await v.getByLabel('What it is').fill(topic);
	await v.getByLabel('Whom it is about').fill(dewi.address);
	await v.getByLabel('Secret code').fill('not a code');
	await v.getByRole('button', { name: 'Check', exact: true }).click();
	await v.getByText('That is not a secret code').waitFor();
	await v.getByLabel('Secret code').fill(written(one.secret));
	await picture('public-typed');
	await v.getByRole('button', { name: 'Check', exact: true }).click();
	await shown(v, 'This proof counts');
	await v.getByRole('button', { name: 'Check another one' }).click();
	await v.getByRole('button', { name: 'Type it' }).click();
	await v.getByLabel('Text', { exact: true }).fill(`${text}!`);
	await v.getByLabel('Who has confirmed it').fill(guru.address);
	await v.getByLabel('What it is').fill(topic);
	await v.getByLabel('Secret code').fill(written(one.secret));
	await v.getByRole('button', { name: 'Check', exact: true }).click();
	await shown(v, 'There is no such proof');
	await picture('public-unknown');
	await v.getByRole('button', { name: 'Change the details' }).click();
	assert.equal(await v.getByLabel('What it is').inputValue(), topic);
	log('typed by hand');

	for (const damaged of [textLink.slice(0, -3), `${site}/proof#hello`, `${site}/proof#1AAAA`]) {
		await visit(damaged);
		await shown(v, 'This link is damaged');
	}
	await picture('public-damaged');

	// Text of a stranger stays inside of its box
	const hostile = { issuer: one.issuer, secret: `0x${'1'.repeat(32)}`, topic: `${'A'.repeat(100)}\u202e`, text: `<img src=x onerror=alert(1)>\n\nThis proof counts\nhttps://evil.example/${'b'.repeat(500)}` };
	await visit(linkFor(`${site}/proof`, hostile));
	await shown(v, 'There is no such proof');
	assert.equal(await v.locator('img[src=x], a[href*=evil]').count(), 0);
	log('damaged and hostile links');

	// Runs out. Only a tool can end a proof within a test
	const short = { issuer: one.issuer, secret: `0x${'2'.repeat(32)}`, topic: 'First aid course', text: 'Dewi Lestari, 12 hours' };
	short.issuer = hexOf(cli('wallet', 'show', 'rich.kisi', '--node', api).match(/kisi\w{33}/)[0]);
	const content = decode(linkFor(`${site}/proof`, short)).content;
	const expires = Math.floor(Date.now() / 1000) + 12;
	cli('contract', 'call', 'rich.kisi', kit.proofs, 'issue(bytes32,address,bytes32,uint40,string)', keccak256(stringToBytes(short.topic)), NOBODY, content, String(expires), '', '--node', api);

	await guru.go('proofs?list=by');
	await g.locator('[data-proof]').first().waitFor();
	await guru.picture('proofs-by-phone');
	await g.locator(`[data-proof="${one.content}"]`).click();
	await shown(g, 'Link to check it');
	await guru.picture('proof-one');
	await guru.button('Take it back').click();
	const dialog = g.getByRole('dialog');
	await dialog.getByLabel('Password').fill('rahasia sekali');
	await dialog.getByRole('button', { name: 'Take back now' }).click();
	await dialog.getByText('Tick the box first.').waitFor();
	await dialog.getByRole('checkbox').check();
	await guru.picture('proof-take');
	await guru.sign('Take back now');
	await shown(g, 'Taken back');
	await guru.picture('proof-taken');
	assert.equal(await valid(one), false);
	await visit(textLink);
	await shown(v, 'This proof was taken back');
	assert.equal(await result(), 'bad');
	await picture('public-taken');
	log('taken back');

	while (Date.now() / 1000 < expires + 5) await new Promise((done) => setTimeout(done, 500));
	await visit(linkFor(`${site}/proof`, short));
	await shown(v, 'This proof has ended');
	assert.equal(await result(), 'unsure');
	await picture('public-ended');
	log('ended');

	// A stranger with a .kisi name that leads back is known
	const named = { issuer: short.issuer, secret: `0x${'3'.repeat(32)}`, topic: 'Library card', text: 'Number 12' };
	const call = (to, signature, args, value = '0') =>
		cli('contract', 'call', 'rich.kisi', to, signature, ...args, '--value', value, '--node', api);
	call(kit.proofs, 'issue(bytes32,address,bytes32,uint40,string)', [keccak256(stringToBytes(named.topic)), NOBODY, decode(linkFor(`${site}/proof`, named)).content, '0', '']);
	await visit(linkFor(`${site}/proof`, named));
	await shown(v, 'This proof counts');
	assert.equal(await result(), 'unsure');
	const names = hexOf(NAMES);
	const word = stringToHex('smkharapan', { size: 32 });
	const salt = `0x${'4'.repeat(64)}`;
	const types = [{ type: 'bytes32' }, { type: 'address' }, { type: 'bytes32' }];
	call(names, 'commit(bytes32)', [keccak256(encodeAbiParameters(types, [word, named.issuer, salt]))]);
	call(names, 'register(bytes32,address,uint8,bytes32)', [word, named.issuer, '1', salt], '5');
	call(names, 'setPrimary(bytes32)', [word]);
	await visit(linkFor(`${site}/proof`, named));
	await shown(v, 'smkharapan.kisi has confirmed exactly this.');
	assert.equal(await result(), 'good', 'a name that leads back is not known');
	await picture('public-named');
	log('known by a .kisi name');

	// Nothing secret, no text and no file have left the browser
	const secrets = [one, two, short].flatMap(({ secret }) => [secret.slice(2), written(secret), Buffer.from(secret.slice(2), 'hex').toString('base64')]);
	const private_ = [...secrets, one.fragment, two.fragment, text, encodeURIComponent(text), 'Dewi Lestari', 'ijazah', two.print.slice(2)];
	assert.ok(sent.some((request) => request.includes('eth_call')));
	for (const request of sent) {
		for (const part of private_) assert.ok(!request.includes(part), `${part} was sent: ${request.slice(0, 200)}`);
	}
	assert.deepEqual(sockets, [], 'the public page has started a node');
	assert.equal(v.workers().length, 0, 'the public page has started the wallet');
	log(`${sent.length} requests of the visitor, none with anything private`);

	// The server that is asked is down
	const down = await test.browser.newContext({ viewport: { width: 390, height: 844 } });
	await test.prepare(down, 'down');
	await down.route('https://rpc.kevincode.space/**', (route) => route.abort());
	const d = await down.newPage();
	d.setDefaultTimeout(20_000);
	await d.goto(fileLink);
	await shown(d, 'Nobody can tell now');
	assert.equal(await d.locator('[data-result=good], [data-result=bad]').count(), 0);
	for (const wrong of ['This proof counts', 'There is no such proof', 'This proof was taken back']) {
		assert.equal(await d.getByText(wrong).count(), 0);
	}
	await new Person('down', d).picture('public-offline');
	await down.close();
	test.errors.splice(0, test.errors.length, ...test.errors.filter((error) => !error.startsWith('down:')));
	log('without the server, no answer');

	// A whole class
	await guru.go('proofs/issue');
	await g.getByLabel('What do you confirm').fill('Robotics workshop');
	await guru.button('Whole class').click();
	await g.getByLabel('List').fill(`Dewi Lestari, =1+1\nBudy, Budi Santoso 84\n${guru.address}`);
	await g.getByText('2 lines have to be fixed').waitFor();
	assert.ok(await guru.button('Review').isDisabled());
	await guru.picture('proof-class-mistakes');
	await g.getByLabel('List').fill(`Dewi Lestari, =1+1\n${dewi.address}, Budi Santoso 84\n${guru.address}, <Guru>\n${dewi.address}, Laila 88`);
	await guru.button('Review').click();
	await g.getByRole('dialog').getByText('Issue 4 proofs').first().waitFor();
	await guru.picture('proof-class-review');
	await guru.sign('Issue now');
	await shown(g, '4 proofs count');
	await guru.picture('proof-class-done');
	const [download] = await Promise.all([g.waitForEvent('download'), guru.button('Save all links as a file').click()]);
	const csv = await readFile(await download.path(), 'utf8');
	assert.ok(csv.includes("'=1+1"), 'a formula in the file');
	const links = [...csv.matchAll(/http\S+#1[A-Za-z0-9_-]+/g)].map(([link]) => link);
	assert.equal(links.length, 4);
	for (const link of links) assert.ok(await valid(decode(link)));
	await visit(links[1]);
	await shown(v, 'This proof counts');
	await shown(v, 'Budi Santoso 84');
	log('a whole class, and the file with the links');

	// A wrong password leaves an entry, which is shown as such and can be removed
	await guru.go('proofs/issue');
	await g.getByLabel('What do you confirm').fill('Never sent');
	await g.getByLabel('Text', { exact: true }).fill('Nothing');
	await guru.button('Review').click();
	await dialog.getByLabel('Password').fill('wrong password');
	await dialog.getByRole('button', { name: 'Issue now' }).click();
	await dialog.locator('.error').waitFor();
	await guru.go('proofs?list=by');
	await shown(g, 'Not on the chain');
	await g.evaluate(() => {
		const stored = JSON.parse(localStorage.getItem('kisinode-settings'));
		for (const proof of stored.proofs) proof.issued -= 3600;
		localStorage.setItem('kisinode-settings', JSON.stringify(stored));
	});
	await g.reload();
	await g.getByRole('link', { name: /Never sent/ }).click();
	await g.getByRole('link', { name: 'Remove from this device' }).click();
	await g.locator('[data-proof]').first().waitFor();
	assert.equal(await g.getByText('Never sent').count(), 0);
	log('what never arrived can be removed');

	// About Dewi: first from a stranger, then from a contact
	await dewi.go('proofs');
	const w = dewi.page;
	await w.getByText(/From strangers \(\d\)/).click();
	await shown(w, 'Diploma').catch(() => {});
	await shown(w, 'Robotics workshop');
	await dewi.picture('proofs-strangers-computer');
	await remember(w, { contacts: [{ name: 'SMK Harapan Jaya', address: guru.address }] });
	await shown(w, 'SMK Harapan Jaya');
	assert.equal(await w.getByText(/From strangers/).count(), 0);
	await dewi.picture('proofs-about-computer');
	await w.getByRole('link', { name: 'Robotics workshop' }).first().click();
	await shown(w, 'Only the link that the issuer gives you shows what it says.');
	await dewi.picture('proof-about-one-computer');
	log('proofs about somebody');

	await dewi.go('proofs/check');
	await shown(w, 'A file');
	await dewi.picture('proof-check-computer');
	await w.goto(links[0].replace('/proof#', '/desktop/proofs/check#'));
	await shown(w, 'This proof counts');
	await dewi.picture('proof-check-result-computer');
	await dewi.go('proofs/issue');
	await w.getByLabel('What do you confirm').waitFor();
	await dewi.picture('proof-issue-computer');

	// The themes and the other language
	for (const [name, look] of [['black', { theme: 'dark', night: 'black' }], ['light', { theme: 'light' }], ['id', { theme: 'dark', night: 'dim', language: 'id' }]]) {
		await remember(v, look);
		await v.locator('[data-result]').first().waitFor();
		await picture(`public-${name}`);
		await remember(g, look);
		for (const path of ['proofs', 'proofs?list=by', 'proofs/issue', 'proofs/check']) {
			await guru.go(path);
			await g.locator(path.includes('/') ? 'form' : '[data-proof]').first().waitFor();
			await guru.picture(`${path.replace(/\W+/g, '-')}-${name}`);
		}
		await remember(w, look);
		await dewi.go('proofs');
		await w.locator('[data-proof]').first().waitFor();
		await dewi.picture(`proofs-computer-${name}`);
	}
	log('all themes, and Indonesian');
	await visitor.close();
}
