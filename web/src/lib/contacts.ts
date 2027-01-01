/** The address book, and reading whatever people type or paste as an address. */
import { app } from './app.svelte';
import { parsePaymentLink } from './format';
import { explain, t } from './i18n/index.svelte';
import { readName, type Receiver } from './nameService';
import { isName } from './names';
import { settings, type Contact } from './settings.svelte';

/** An address in any format, a payment link or a name such as `budi.kisi`. Fails with a
 * text for the user. */
export async function readAddress(text: string): Promise<Receiver> {
	const typed = parsePaymentLink(text).address;
	if (isName(typed)) return readName(typed);
	return app.call('readAddress', typed).catch((error: Error) => {
		throw new Error(explain(error.message));
	});
}

export function contactNamed(text: string): Contact | undefined {
	const wanted = text.trim();
	const { contacts } = settings.stored;
	return (
		// Older versions allowed two names that only differ in capital letters
		contacts.find(({ name }) => name === wanted) ??
		contacts.find(({ name }) => name.toLowerCase() === wanted.toLowerCase())
	);
}

/** The same, but the name of a contact works too. */
export const readReceiver = async (text: string): Promise<Receiver> =>
	readAddress(contactNamed(text)?.address ?? text);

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
	const isSame = (other: Contact) =>
		other.name.toLowerCase() === contact.name.toLowerCase() || other.address === address;
	if (contacts.some(isSame)) {
		throw new Error(t().contacts.exists);
	}
	settings.set({ contacts: [...contacts, contact].sort((a, b) => a.name.localeCompare(b.name)) });
}

export function removeContact({ address }: Contact): void {
	settings.set({ contacts: settings.stored.contacts.filter((other) => other.address !== address) });
}
