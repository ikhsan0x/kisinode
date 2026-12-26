/** The address book, and reading whatever people type or paste as an address. */
import { app } from './app.svelte';
import { parsePaymentLink } from './format';
import { explain, t } from './i18n/index.svelte';
import { settings, type Contact } from './settings.svelte';

/** An address in any format, or a payment link. Fails with a text for the user. */
export async function readAddress(text: string): Promise<{ address: string; hex: string }> {
	return app.call('readAddress', parsePaymentLink(text).address).catch((error: Error) => {
		throw new Error(explain(error.message));
	});
}

/** The same, but the name of a contact works too. */
export async function readReceiver(text: string): Promise<string> {
	const wanted = text.trim().toLowerCase();
	const contact = settings.stored.contacts.find(({ name }) => name.toLowerCase() === wanted);
	return contact?.address ?? (await readAddress(text)).address;
}

export function findContacts(query: string): Contact[] {
	const wanted = query.trim().toLowerCase();
	return settings.stored.contacts.filter(({ name, address }) =>
		`${name} ${address}`.toLowerCase().includes(wanted)
	);
}

/** Fails with a text for the user. */
export async function addContact(name: string, text: string): Promise<void> {
	const { address } = await readAddress(text);
	const { contacts } = settings.stored;
	const contact = { name: name.trim(), address };
	if (contacts.some((other) => other.name === contact.name || other.address === address)) {
		throw new Error(t().contacts.exists);
	}
	settings.set({ contacts: [...contacts, contact].sort((a, b) => a.name.localeCompare(b.name)) });
}

export function removeContact({ address }: Contact): void {
	settings.set({ contacts: settings.stored.contacts.filter((other) => other.address !== address) });
}
