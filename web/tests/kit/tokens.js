// Tokens, collections and unique tokens: on a phone from end to end, then the same pages
// once on a computer.
import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { decodeFunctionResult, encodeEventTopics, encodeFunctionData, erc20Abi } from 'viem';
import interfaces from '../../../contracts/build/kit.json';

const WAIT = { timeout: 45_000 };
const UNITS = 10n ** 18n;

export default async function (test, log) {
	const { KisiFactory, KisiCollection, KisiToken } = interfaces;
	const ask = async (to, abi, functionName, args = []) => {
		const data = encodeFunctionData({ abi, functionName, args });
		const answer = await test.ask('eth_call', { to, data }, 'latest');
		return decodeFunctionResult({ abi, functionName, data: answer });
	};
	const logs = async (address, abi, eventName, args) =>
		test.ask('eth_getLogs', {
			address,
			topics: encodeEventTopics({ abi, eventName, args }),
			fromBlock: '0x0',
			toBlock: 'latest'
		});
	const hexIn = (topic) => `0x${topic.slice(-40)}`;
	/** The `0x…` of the newest thing that the factory has made. */
	const newest = async (eventName) => hexIn((await logs(test.kit.tokens, KisiFactory, eventName)).at(-1).topics[1]);
	const same = (a, b) => assert.equal(a.toLowerCase(), b.toLowerCase());

	const rani = await test.Person.create('Rani');
	const budi = await test.Person.create('Budi', { kisi: '5' });
	const { page } = rani;
	const shows = (text, person = rani) => person.page.getByText(text, { exact: true }).first().waitFor(WAIT);
	const fill = (label, value) => page.getByLabel(label, { exact: true }).fill(value);
	const review = () => rani.button('Review');

	await page.goto(`${test.site}/app/settings/contacts`);
	await rani.button('Add a contact').first().click();
	await page.getByLabel('Name', { exact: true }).fill('Budi');
	await page.getByLabel('Address', { exact: true }).fill(budi.address);
	await rani.button('Save').click();
	await shows('Budi');

	log('mistakes in the form of a token');
	await rani.go('tokens');
	await page.getByLabel('Name of the token').waitFor(WAIT);
	await rani.picture('token-empty');
	assert.ok(await review().isDisabled());
	await page.getByLabel('Name of the token').focus();
	await page.getByLabel('Symbol').focus();
	await shows('Give the token a name.');
	await fill('How many', '1,5');
	await shows('Write a number, such as 1000000.');
	await fill('Name of the token', 'Kopi Susu');
	await fill('Symbol', 'KOPI');
	await fill('How many', '1,000,000');
	await page.getByRole('radio', { name: 'Yes, up to a limit' }).check();
	await fill('Never more than', '500000');
	await shows('The limit has to be at least 1,000,000, because that many are made now.');
	assert.ok(await review().isDisabled());
	await rani.picture('token-mistakes');
	await page.getByRole('radio', { name: 'No, never' }).check();

	log('creates a token that never gets more');
	await rani.picture('token-filled');
	await review().click();
	await page.getByRole('dialog').getByText('Create KOPI').waitFor(WAIT);
	await page.getByRole('dialog').getByLabel('Password').waitFor(WAIT);
	await rani.picture('token-review');
	await rani.sign('Create now');
	// The block can be there before anybody has looked
	await page.getByText(/^(Creating KOPI|KOPI is ready)$/).first().waitFor(WAIT);
	await rani.picture('token-wait');
	await shows('KOPI is ready');
	await rani.picture('token-done');
	const kopi = await newest('TokenCreated');
	const raniHex = hexIn((await logs(kopi, erc20Abi, 'Transfer'))[0].topics[2]);
	assert.equal(await ask(kopi, KisiToken, 'totalSupply'), 1_000_000n * UNITS);
	assert.equal(await ask(kopi, KisiToken, 'balanceOf', [raniHex]), 1_000_000n * UNITS);
	assert.equal(BigInt(await ask(kopi, KisiToken, 'owner')), 0n);

	log('finds it on the home page, and sends some');
	await page.goto(`${test.site}/app`);
	await page.getByRole('link', { name: /Kopi Susu/ }).click(WAIT);
	await shows('You made this token');
	await shows('There will never be more');
	await fill('To', budi.address);
	await fill('Amount (KOPI)', '40');
	await review().click();
	await page.getByRole('dialog').getByLabel('Password').waitFor(WAIT);
	await rani.sign('Send now');
	await page.getByTestId('progress').and(page.locator('[data-included=true]')).waitFor(WAIT);
	const budiHex = hexIn((await logs(kopi, erc20Abi, 'Transfer')).at(-1).topics[2]);
	assert.equal(await ask(kopi, KisiToken, 'balanceOf', [budiHex]), 40n * UNITS);
	assert.equal(await ask(kopi, KisiToken, 'balanceOf', [raniHex]), 999_960n * UNITS);

	log('makes more of a token up to its limit, and closes it');
	await rani.go('tokens');
	await fill('Name of the token', 'Points');
	await fill('Symbol', 'PTS');
	await fill('How many', '10');
	await page.getByRole('radio', { name: 'Yes, up to a limit' }).check();
	await fill('Never more than', '100');
	await page.getByText('More', { exact: true }).click();
	await fill('Decimal places', '0');
	await review().click();
	await page.getByRole('dialog').getByLabel('Password').waitFor(WAIT);
	await rani.sign('Create now');
	await shows('PTS is ready');
	const points = await newest('TokenCreated');
	await page.getByRole('link', { name: 'Send PTS' }).click();
	await rani.page.getByRole('button', { name: /^Make more/ }).click(WAIT);
	const dialog = page.getByRole('dialog');
	await dialog.getByLabel('Amount').fill('91');
	await dialog.getByText('That is 1 PTS more than the limit allows.').waitFor();
	assert.ok(await dialog.getByRole('button', { name: 'Review' }).isDisabled());
	await dialog.getByLabel('Amount').fill('5');
	await dialog.getByRole('button', { name: 'Review' }).click();
	await dialog.getByLabel('Password').waitFor(WAIT);
	await rani.sign('Make more');
	await page.getByTestId('supply').getByText('15 PTS').waitFor(WAIT);
	assert.equal(await ask(points, KisiToken, 'totalSupply'), 15n);
	await rani.picture('token-own');
	await page.getByRole('button', { name: /^Never make more/ }).click();
	await dialog.getByLabel('Password').waitFor(WAIT);
	await rani.sign('Never make more');
	// Not without the tick
	await dialog.getByRole('alert').getByText('I understand that this is forever').waitFor();
	assert.notEqual(BigInt(await ask(points, KisiToken, 'owner')), 0n);
	await dialog.getByRole('checkbox').check();
	await rani.sign('Never make more');
	await shows('There will never be more');
	assert.equal(BigInt(await ask(points, KisiToken, 'owner')), 0n);

	log('the old page leads to the new one');
	await page.goto(`${test.site}/app/contracts/token`);
	await page.waitForURL(`${test.site}/app/tokens`);

	log('creates a collection');
	await rani.go('tokens/collections');
	await shows('No collection yet');
	await rani.picture('made-none');
	await page.getByRole('link', { name: 'Create a collection' }).click();
	await fill('Name of the collection', 'Sertifikat XI RPL 1');
	await fill('Symbol', 'SRT11');
	await fill('How many at most', '0');
	await shows('At least 1.');
	assert.ok(await review().isDisabled());
	await rani.picture('collection-mistakes');
	await fill('How many at most', '35');
	await review().click();
	await page.getByRole('dialog').getByLabel('Password').waitFor(WAIT);
	await rani.picture('collection-review');
	await rani.sign('Create now');
	await shows('Sertifikat XI RPL 1 is ready');
	await rani.picture('collection-done');
	const collection = await newest('CollectionCreated');
	assert.equal(await ask(collection, KisiCollection, 'maxSupply'), 35n);
	await page.getByRole('link', { name: 'Make tokens' }).click();

	log('makes tokens for a list that takes two transactions');
	await rani.button('A list').click();
	const list = page.getByLabel('List', { exact: true });
	await list.fill('Budy, ipfs://c/1.pdf\nBudi, ipfs://c/ 2.pdf');
	await shows('2 lines have to be fixed. Nothing was sent.');
	assert.ok(await review().isDisabled());
	await rani.picture('mint-mistakes');
	await list.fill(Array.from({ length: 36 }, () => 'Budi').join('\n'));
	await shows('Only 35 are left in this collection, and the list has 36.');
	assert.ok(await review().isDisabled());
	const others = Array.from({ length: 22 }, () => `0x${randomBytes(20).toString('hex')}`);
	const receivers = [budiHex, ...others];
	await list.fill(['Budi\tipfs://c/1.pdf', ...others.map((hex, i) => `${hex},ipfs://c/${i + 2}.pdf`)].join('\n'));
	await review().click(WAIT);
	await dialog.getByTestId('parts').getByText(/^2 transactions/).waitFor(WAIT);
	await dialog.getByText('Transaction 1 of 2').waitFor();
	await dialog.getByLabel('Password').waitFor(WAIT);
	await rani.picture('mint-review');
	await rani.sign('Make now');
	await page.getByRole('button', { name: 'Sign transaction 2 of 2' }).waitFor(WAIT);
	assert.equal(await ask(collection, KisiCollection, 'minted'), 20n);
	await shows('20 of 23 tokens are made');
	assert.equal(await page.locator('[data-made=true]').count(), 20);
	assert.equal(await page.locator('[data-made=false]').count(), 3);
	await rani.picture('mint-halfway');
	// Closing the review keeps what is left
	await rani.button('Sign transaction 2 of 2').click();
	await dialog.getByLabel('Password').waitFor(WAIT);
	await page.keyboard.press('Escape');
	await rani.button('Sign transaction 2 of 2').click();
	await dialog.getByText('Transaction 2 of 2').waitFor();
	await dialog.getByLabel('Password').waitFor(WAIT);
	await rani.sign('Make now');
	await shows('23 tokens were made');
	await rani.picture('mint-done');
	assert.equal(await ask(collection, KisiCollection, 'minted'), 23n);
	for (const [i, hex] of receivers.entries()) {
		same(await ask(collection, KisiCollection, 'ownerOf', [BigInt(i + 1)]), hex);
		assert.equal(await ask(collection, KisiCollection, 'tokenURI', [BigInt(i + 1)]), `ipfs://c/${i + 1}.pdf`);
	}

	log('the receiver sees it');
	await budi.go('tokens/unique');
	await shows('Number 1', budi);
	await budi.picture('unique-budi');

	log('makes two for herself, one with a link that must not run');
	const mintOne = async (link) => {
		await page.goto(`${test.site}/app/tokens/collections`);
		await page.getByRole('link', { name: /Sertifikat XI RPL 1/ }).click(WAIT);
		await page.getByRole('link', { name: 'Make tokens' }).click(WAIT);
		await page.getByLabel('For whom').fill(rani.address);
		await page.getByLabel('For whom').press('Tab');
		await page.locator(`[data-address="${rani.address}"]`).waitFor(WAIT);
		await fill('Link', link);
		await review().click(WAIT);
		await dialog.getByLabel('Password').waitFor(WAIT);
		await rani.sign('Make now');
		await shows('1 token was made');
	};
	await mintOne('https://example.org/rani.pdf');
	await mintOne('javascript:alert(1)');
	await page.getByRole('link', { name: 'See the collection' }).click();
	await shows('25 of 35 made');
	// The rest of them on demand
	await rani.button('and 21 more').click();
	await page.locator('[data-token="2"]').waitFor(WAIT);
	await page.locator('[data-token="25"]').waitFor(WAIT);
	await rani.picture('collection-filled');
	await page.locator('[data-token="25"]').click();
	await rani.button('Open the link').click(WAIT);
	await dialog.getByText('javascript:alert(1)').waitFor();
	assert.equal(await page.locator('a[href^="javascript:" i]').count(), 0);
	assert.equal(await dialog.getByRole('link').count(), 0);
	await rani.picture('unique-link');
	await rani.button('Cancel').click();

	log('gives one away');
	await rani.go('tokens/unique');
	await shows('Number 24');
	await rani.picture('unique-yours');
	await page.getByRole('link', { name: /Number 24/ }).click();
	await rani.button('Give away').waitFor(WAIT);
	await rani.picture('unique-one');
	await rani.button('Give away').click(WAIT);
	// A contract that cannot hold it would keep it forever
	await dialog.getByLabel('To').fill(test.kit.proofs);
	await dialog.getByLabel('To').press('Tab');
	await dialog.locator('[data-address]').waitFor(WAIT);
	await dialog.getByRole('button', { name: 'Review' }).click();
	await dialog.getByText(/is a contract that cannot hold unique tokens/).waitFor(WAIT);
	await rani.picture('give-cannot');
	await dialog.getByRole('button', { name: 'Budi' }).click();
	await dialog.locator(`[data-address="${budi.address}"]`).waitFor(WAIT);
	await dialog.getByRole('button', { name: 'Review' }).click();
	await dialog.getByLabel('Password').waitFor(WAIT);
	await rani.sign('Give away now');
	await shows('#24 now belongs to Budi');
	await rani.picture('given');
	same(await ask(collection, KisiCollection, 'ownerOf', [24n]), budiHex);
	await budi.go('tokens/unique');
	await shows('Number 24', budi);

	log('the same on a computer');
	const sari = await test.Person.create('Sari', { wide: true });
	const wide = sari.page;
	const dialogWide = wide.getByRole('dialog');
	const signWide = async (button) => {
		await dialogWide.getByLabel('Password').waitFor(WAIT);
		await sari.sign(button);
	};
	await sari.go('tokens');
	await wide.getByLabel('Name of the token').fill('Kopi Susu');
	await wide.getByLabel('Symbol').fill('KOPI');
	await wide.getByLabel('How many').fill('1000000');
	await sari.picture('pc-token-filled');
	await sari.button('Review').click(WAIT);
	await dialogWide.getByLabel('Password').waitFor(WAIT);
	await sari.picture('pc-token-review');
	await signWide('Create now');
	await shows('KOPI is ready', sari);
	await sari.picture('pc-token-done');
	await wide.getByRole('link', { name: 'Send KOPI' }).click();
	await shows('You made this token', sari);
	await sari.picture('pc-token-own');
	await sari.go('tokens/collections');
	await shows('No collection yet', sari);
	await wide.getByRole('link', { name: 'Create a collection' }).click();
	await wide.getByLabel('Name of the collection').fill('Tiket Pensi 2027');
	await wide.getByLabel('Symbol').fill('PENSI');
	await wide.getByLabel('How many at most').fill('150');
	await sari.picture('pc-collection-filled');
	await sari.button('Review').click(WAIT);
	await signWide('Create now');
	await shows('Tiket Pensi 2027 is ready', sari);
	await sari.picture('pc-collection-done');
	await wide.getByRole('link', { name: 'Make tokens' }).click();
	await sari.button('A list').click();
	await wide.getByLabel('List', { exact: true }).fill([sari.address, rani.address, budi.address].map((a, i) => `${a}, ipfs://t/${i}`).join('\n'));
	await sari.picture('pc-mint-list');
	await sari.button('Review').click(WAIT);
	await dialogWide.getByLabel('Password').waitFor(WAIT);
	await sari.picture('pc-mint-review');
	await signWide('Make now');
	await shows('3 tokens were made', sari);
	await sari.picture('pc-mint-done');
	await wide.getByRole('link', { name: 'See the collection' }).click();
	await shows('3 of 150 made', sari);
	await sari.picture('pc-collection');
	await sari.go('tokens/unique');
	await shows('Number 1', sari);
	await sari.picture('pc-unique');
	await sari.go('tokens/collections');
	await shows('3 of 150 made', sari);
	await sari.picture('pc-made');
	await wide.getByRole('link', { name: /Tiket Pensi 2027/ }).click();
	await wide.locator('[data-token="1"] a').click(WAIT);
	await sari.button('Give away').waitFor(WAIT);
	await sari.picture('pc-unique-one');

	log('the other themes, and Indonesian');
	const look = async (person, change, name, paths) => {
		await person.page.evaluate((change) => {
			const stored = JSON.parse(localStorage.getItem('kisinode-settings') ?? '{}');
			localStorage.setItem('kisinode-settings', JSON.stringify({ version: 2, ...stored, ...change }));
		}, change);
		for (const [path, ready] of paths) {
			await person.go(path);
			await person.page.getByText(ready).first().waitFor(WAIT);
			await person.picture(`${name}-${path.replaceAll('/', '-')}`);
		}
	};
	const pages = (create, made, yours) => [
		['tokens', create],
		['tokens/collections', made],
		['tokens/unique', yours]
	];
	const english = pages('Name of the token', '3 of 150 made', 'Number 1');
	await look(sari, { night: 'black' }, 'black', english);
	await look(sari, { theme: 'light' }, 'light', english);
	await look(sari, { theme: 'dark', night: 'dim', language: 'id' }, 'id', pages('Nama token', '3 dari 150 sudah dibuat', 'Nomor 1'));
	await look(rani, { theme: 'light', language: 'id' }, 'id-light', pages('Nama token', '25 dari 35 sudah dibuat', 'Nomor 25'));
	await page.setViewportSize({ width: 360, height: 760 });
	await look(rani, { theme: 'dark', night: 'black' }, 'narrow', pages('Nama token', '25 dari 35 sudah dibuat', 'Nomor 25'));
}
