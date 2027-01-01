// What happens to transactions while the network is out of reach, or the same wallet is used on
// two devices.
import assert from 'node:assert/strict';

export default async function (test, log) {
	const phone = await test.Person.create('Phone');
	const laptop = await phone.onOtherDevice('Laptop');
	const { page } = laptop;
	const count = async () => Number(await test.ask('eth_getTransactionCount', phone.address, 'latest'));
	const password = page.getByRole('dialog').getByLabel('Password');
	const fill = async (person, symbol) => {
		await person.go('tokens');
		await person.page.getByLabel('Name of the token').fill('Kopi Susu');
		await person.page.getByLabel('Symbol').fill(symbol);
		await person.page.getByLabel('How many').fill('10');
		await person.button('Review').click();
	};
	await page.getByText('100', { exact: true }).waitFor();

	// A page that has just loaded knows nobody yet, and its chain may be old
	laptop.cut();
	await fill(laptop, 'OLD');
	await page.getByText('Connecting to other nodes first').waitFor();
	assert.equal(await password.count(), 0, 'nobody may sign with an old chain');
	await laptop.picture('connection-none');
	laptop.connect();
	await password.waitFor({ timeout: 60_000 });
	log('nothing is signed before the node has caught up');

	// The laptop is offline while the phone sends, so both use the same number
	laptop.cut();
	await fill(phone, 'NEW');
	await phone.sign('Create now');
	await phone.page.getByText('NEW is ready').waitFor();
	assert.equal(await count(), 1);
	await laptop.sign('Create now');
	await page.getByText('Creating OLD').waitFor();
	laptop.connect();
	await page.getByText('The network did not take this transaction').waitFor({ timeout: 60_000 });
	await laptop.picture('connection-lost');
	assert.equal(await count(), 1);
	await laptop.button('Try again').click();
	await laptop.button('Review').click();
	await laptop.sign('Create now');
	await page.getByText('OLD is ready').waitFor();
	assert.equal(await count(), 2);
	log('a transaction that came too late is not shown as waiting forever');
	test.errors.splice(0, test.errors.length, ...test.errors.filter((error) => !/^Laptop: WebSocket/.test(error)));
}
