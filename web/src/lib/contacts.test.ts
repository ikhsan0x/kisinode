import { beforeEach, describe, expect, test } from 'bun:test';
import { address, fakeNode, freshSettings } from '../../scripts/fake-node';
import { addContact, readReceiver } from './contacts';
import { settings } from './settings.svelte';

beforeEach(() => {
	freshSettings();
	fakeNode();
});

describe('a contact', () => {
	test('cannot have the name of another one in other letters', async () => {
		await addContact('Budi', address('2'));
		await expect(addContact('budi', address('3'))).rejects.toThrow();
		await expect(addContact('Dewi', address('2'))).rejects.toThrow();
		expect((await readReceiver('BUDI')).address).toBe(address('2'));
	});

	test('is the one that is spelled like this, if there are two from an older version', async () => {
		const contacts = [
			{ name: 'Budi', address: address('2') },
			{ name: 'budi', address: address('3') }
		];
		freshSettings({ contacts });
		expect((await readReceiver(' budi ')).address).toBe(address('3'));
		expect((await readReceiver('Budi')).address).toBe(address('2'));
	});
});

test('a deleted wallet leaves nothing behind, except how the site looks', () => {
	freshSettings({
		theme: 'light',
		decimal: ',',
		contacts: [{ name: 'Budi', address: address('2') }],
		sites: [{}] as never,
		paidNames: { 'budi.kisi': address('2') },
		shared: [{ address: address('4'), name: 'Kas' }],
		proofs: [{}] as never
	});
	settings.forgetWallet();
	const { theme, decimal, contacts, sites, paidNames, shared, proofs } = settings.stored;
	expect([theme, decimal]).toEqual(['light', ',']);
	expect([contacts, sites, paidNames, shared, proofs]).toEqual([[], [], {}, [], []]);
});
