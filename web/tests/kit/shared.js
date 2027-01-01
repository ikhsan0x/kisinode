// Shared wallets, see kips/kip-17.md. Three people look after the cash box of a class.
import assert from 'node:assert/strict';

const COLD = 'The wallet only has';

export default async function (test, log) {
	const [rani, dewi, sari] = await Promise.all([
		test.Person.create('Rani'),
		test.Person.create('Dewi', { wide: true }),
		test.Person.create('Sari', { kisi: '0' })
	]);
	const shop = /kisi\w{33}/.exec(test.cli('wallet', 'create', 'shop.kisi'))[0];
	const budi = /kisi\w{33}/.exec(test.cli('wallet', 'create', 'budi.kisi'))[0];
	const people = { Dewi: dewi.address, Sari: sari.address, Rani: rani.address, Toko: shop, Budi: budi };
	for (const person of [rani, dewi, sari]) {
		await person.page.evaluate((people) => {
			const settings = JSON.parse(localStorage.getItem('kisinode-settings') ?? '{}');
			settings.contacts = Object.entries(people).map(([name, address]) => ({ name, address }));
			localStorage.setItem('kisinode-settings', JSON.stringify(settings));
		}, people);
	}
	const balance = async (address) => {
		const units = BigInt(await test.ask('eth_getBalance', address, 'latest'));
		return String(Number(units) / 1e18);
	};

	// Created with a phone
	const { page } = rani;
	await rani.go('shared');
	await page.getByText('You belong to none yet').waitFor();
	await rani.picture('shared-none');
	await page.getByRole('link', { name: 'Create a shared wallet' }).click();
	await page.getByLabel('Name, only for you').fill('Kas XI RPL 1');
	const review = rani.button('Review');
	assert.ok(await review.isDisabled(), 'nobody else belongs to it');
	await rani.button('Dewi').click();
	await page.getByText('Everybody has to agree, always').waitFor();
	assert.ok(await review.isDisabled(), 'the risk is not accepted');
	await page.getByLabel('Add a person').fill(sari.address);
	await page.getByLabel('Add a person').press('Enter');
	await page.getByText('2 of 3: one may lose').waitFor();
	await page.getByLabel('Add a person').fill(dewi.address);
	await page.getByLabel('Add a person').press('Enter');
	await page.getByText('Dewi is in the list already.').waitFor();
	await page.getByLabel('Add a person').fill('');
	await rani.button('1 of 3').click();
	await page.getByText('Anybody can take everything alone').waitFor();
	assert.ok(await review.isDisabled());
	await rani.picture('shared-risky');
	await rani.button('Take 2 of 3').click();
	await rani.picture('shared-new');
	await review.click();
	await page.getByRole('dialog').getByText('Check every address').waitFor();
	await rani.picture('shared-review');
	await rani.sign('Create now');
	await page.getByText('Kas XI RPL 1 is ready').waitFor();
	await rani.picture('shared-done');
	await page.getByRole('link', { name: 'Open it' }).click();
	await page.getByTestId('shared-balance').waitFor();
	const wallet = new URL(page.url()).searchParams.get('w');
	log('a shared wallet is created with a phone');

	// Everybody finds it without doing anything
	test.cli('wallet', 'send', 'rich.kisi', wallet, '500', '--node', test.api);
	await page.getByText('500 KISI').waitFor();
	await dewi.go('shared');
	await dewi.page.getByRole('cell', { name: '500 KISI' }).waitFor({ timeout: 70_000 });
	await dewi.picture('shared-list-wide');
	log('the others find it by themselves');

	// One proposes, the last one needed pays at once
	await rani.go(`shared/propose?w=${wallet}`);
	await page.getByLabel('Amount').fill('501');
	await page.getByText(`${COLD} 500 KISI.`).waitFor();
	await rani.button('Toko').click();
	assert.ok(await review.isDisabled(), 'more than there is');
	await page.getByLabel('Amount').fill('150.5');
	await rani.picture('shared-propose');
	await review.click();
	await rani.picture('shared-propose-review');
	await rani.sign('Propose now');
	await page.getByText('Proposed. Now the others decide').waitFor();
	await rani.picture('shared-proposed');
	await page.getByRole('link', { name: 'See the proposal' }).click();
	await page.getByText('You have agreed').waitFor();
	assert.equal(await page.getByTestId('agreed').textContent(), '1 of 2 agreed');
	assert.equal(await rani.button('Agree and pay now').count(), 0, 'nobody can agree twice');
	await rani.picture('shared-agreed');

	await dewi.go('');
	await dewi.page.getByText('Waiting for you').waitFor();
	await dewi.picture('shared-overview');
	await dewi.page.getByRole('link', { name: /Rani asks: do you agree/ }).click();
	assert.equal(await dewi.page.getByTestId('deed').textContent(), '150.5 KISI');
	assert.equal(await dewi.page.locator(`[data-address="${shop}"]`).count(), 1, 'the whole address is there');
	await dewi.picture('shared-proposal-wide');
	await dewi.button('Agree and pay now').click();
	await dewi.page.getByRole('dialog').getByLabel('Password').waitFor();
	await dewi.picture('shared-pay-review');
	await dewi.sign('Agree and pay now');
	await dewi.page.getByText('150.5 KISI were paid').waitFor();
	assert.equal(await balance(shop), '150.5');
	assert.equal(await balance(wallet), '349.5');
	await dewi.picture('shared-paid');
	log('the last one needed pays with the same transaction');

	// Taken back, agreed to again with a signature, and paid by a third one
	await dewi.go(`shared/propose?w=${wallet}&to=${shop}&amount=20`);
	await dewi.button('Review').click();
	await dewi.sign('Propose now');
	await dewi.page.getByRole('link', { name: 'See the proposal' }).click();
	await dewi.page.getByRole('button', { name: /Take my agreement back/ }).click();
	await dewi.sign('Take my agreement back');
	await dewi.page.getByText('0 of 2 agreed').waitFor();
	const id = new URL(dewi.page.url()).searchParams.get('id');
	assert.equal(id, '2');

	// Sari has no KISI, and the network does not know her key yet
	const path = `shared/proposal?w=${wallet}&id=2`;
	await sari.go(path);
	await sari.page.getByText('Other ways to agree').click();
	await sari.button('Make a signature').click();
	await sari.page.getByText('has never sent anything').waitFor();
	test.cli('wallet', 'send', 'rich.kisi', sari.address, '1', '--node', test.api);
	await sari.go('');
	await sari.page.getByTestId('balance').getByText('1', { exact: true }).waitFor();
	await sari.go(path);
	await sari.button('Agree').click();
	await sari.sign('Agree');
	await sari.page.getByText('1 of 2 agreed').waitFor();
	await rani.go(path);
	await page.getByText('Other ways to agree').click();
	await rani.button('Make a signature').click();
	await rani.picture('shared-sign');
	await rani.sign('Make a signature');
	const signature = await page.getByTestId('signature').textContent();
	assert.match(signature, /^0x[0-9a-f]{4840}$/);
	await rani.picture('shared-signed');

	const sendSignature = async (name, text) => {
		await sari.go(path);
		await sari.page.getByText('Other ways to agree').click();
		await sari.button('Send a signature').click();
		await sari.page.getByRole('dialog').getByLabel(name, { exact: true }).check();
		await sari.page.getByLabel('Signature', { exact: true }).fill(text);
		await sari.page.getByRole('dialog').getByRole('button', { name: 'Review' }).click();
	};
	// Of somebody else, then with one letter changed
	const last = signature.at(-1) === '0' ? '1' : '0';
	for (const [name, text] of [['Dewi', signature], ['Rani', signature.slice(0, -1) + last]]) {
		await sendSignature(name, text);
		await sari.page.getByText('This signature does not fit').waitFor();
	}
	assert.equal(await sari.page.getByLabel('Password').count(), 0, 'a wrong signature costs nothing');
	await sari.picture('shared-wrong-signature');
	await sendSignature('Rani', signature);
	await sari.sign('Send a signature');
	await sari.page.getByText('Enough have agreed').waitFor();
	await sari.picture('shared-ready');
	await sari.button('Pay now').click();
	await sari.sign('Pay now');
	await sari.page.getByText('20 KISI were paid').waitFor();
	assert.equal(await balance(shop), '170.5');
	log('a signature counts like a transaction, and only for its owner');

	// Somebody leaves
	await rani.go(`shared/people?w=${wallet}`);
	await page.getByText('Nothing is different yet.').waitFor();
	await page.getByRole('button', { name: 'Remove Sari' }).click();
	await rani.button('Budi').click();
	await rani.picture('shared-people');
	await review.click();
	await page.getByRole('dialog').getByText('leaves').waitFor();
	await rani.picture('shared-people-review');
	await rani.sign('Propose now');
	await page.getByRole('link', { name: 'See the proposal' }).click();
	await dewi.go(`shared/proposal?w=${wallet}&id=3`);
	await dewi.page.getByText('joins').waitFor();
	await dewi.picture('shared-people-proposal');
	await dewi.button('Agree and do it now').click();
	await dewi.sign('Agree and do it now');
	await dewi.page.getByText('It has happened').waitFor();
	await dewi.go(`shared/wallet?w=${wallet}`);
	await dewi.page.locator(`[data-person="${budi}"]`).waitFor();
	await dewi.page.getByText('It has happened').waitFor();
	await dewi.picture('shared-wallet-wide');
	await sari.go(`shared/wallet?w=${wallet}`);
	await sari.page.getByText('you can only look').waitFor();
	assert.equal(await sari.page.getByRole('link', { name: 'Propose' }).count(), 0);
	await sari.go('shared');
	await sari.page.getByText('You belong to none yet').waitFor();
	log('people change only together');

	// Budi proposes something that this wallet does not understand
	test.cli('wallet', 'send', 'rich.kisi', budi, '5', '--node', test.api);
	const soon = Math.floor(Date.now() / 1000) + 3_600;
	const strange = `[(${test.kit.proofs},0,0xdeadbeef)]`;
	const propose = 'propose((address,uint256,bytes)[],uint40)';
	test.cli('contract', 'call', 'budi.kisi', wallet, propose, strange, String(soon), '--node', test.api);
	await rani.go(`shared/proposal?w=${wallet}&id=4`);
	await page.getByText('Kisinode cannot tell what this does').waitFor();
	assert.ok(await rani.button('Agree').isDisabled());
	assert.equal(await rani.button('Agree and do it now').count(), 0);
	await rani.picture('shared-odd');
	await page.getByLabel('I know this contract and what it does').check();
	assert.ok(await rani.button('Agree').isEnabled());
	log('what nobody understands needs a tick');

	// A copy of the contract that the factory has not made
	await sari.page.getByRole('button', { name: /Add one by its address/ }).click();
	await sari.page.getByLabel('Address of the wallet').fill(test.kit.proofs);
	await sari.button('Add').click();
	await sari.page.getByText('This is not a real shared wallet.').waitFor();
	await rani.go(`shared/wallet?w=${wallet}`);
	await page.getByTestId('shared-balance').waitFor();
	await rani.picture('shared-wallet');
	log('only real ones can be added');

	// Without the server, nobody can tell what a proposal does, and nobody can agree
	const { page: alone } = dewi;
	await alone.context().route('https://rpc.kevincode.space/**', (route) => route.abort());
	await dewi.go(`shared/proposal?w=${wallet}&id=4`);
	await alone.getByText('Nobody can tell what this does').waitFor({ timeout: 40_000 });
	assert.equal(await dewi.button('Agree').count(), 0);
	// Or this browser would go on to ask, and to complain
	await alone.context().close();
	assert.ok(test.errors.every((error) => error.includes('ERR_FAILED')), test.errors.join());
	test.errors.length = 0;
	log('nobody agrees to something that nobody knows');

	// Narrow phones, the other language and the light theme
	await page.setViewportSize({ width: 360, height: 740 });
	await page.evaluate(() => {
		const settings = JSON.parse(localStorage.getItem('kisinode-settings'));
		localStorage.setItem('kisinode-settings', JSON.stringify({ ...settings, language: 'id', theme: 'light' }));
	});
	for (const [name, path] of Object.entries({
		list: 'shared',
		new: 'shared/new',
		wallet: `shared/wallet?w=${wallet}&payin=1`,
		propose: `shared/propose?w=${wallet}`,
		people: `shared/people?w=${wallet}`,
		paid: `shared/proposal?w=${wallet}&id=1`,
		odd: `shared/proposal?w=${wallet}&id=4`,
		home: ''
	})) {
		await rani.page.goto(`${test.site}/app/${path}`);
		await page.locator('main section, main form').first().waitFor();
		await page.waitForTimeout(600);
		await rani.picture(`shared-id-${name}`);
	}
	log('everything fits on narrow phones');
}
