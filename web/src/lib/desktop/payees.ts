/** People who get KISI or a token, as many as one transaction can pay. */
import { readReceiver } from '#lib/contacts.ts';
import { parseAmount, parsePaymentLink, toUnits } from '#lib/format.ts';
import type { Payment } from '#lib/many.ts';
import { settings } from '#lib/settings.svelte.ts';
import { pick } from './texts/index.ts';
import * as texts from './texts/wallet.ts';

export interface Payee extends Payment {
	/** As the user wrote it: a name or an address. */
	to: string;
}

export interface Problem {
	line: number;
	text: string;
}

/** Everything up to the last separator is the person, because names contain spaces. */
const LINE = /^"?(.+?)"?(?:\s*[,;=]\s*|\s+)"?([\d.,]+)"?(?:\s*KISI)?$/i;

/** Reads lines such as `Dewi, 25`, or `kisi... 25` from a spreadsheet. Tells about every
 * line that is wrong. */
export async function readList(list: string): Promise<{ payees: Payee[]; problems: Problem[] }> {
	const text = pick(texts).list;
	const read = list.split(/\r?\n/).map(async (whole, i): Promise<Payee | Problem | null> => {
		const line = i + 1;
		if (!whole.trim()) return null;
		const link = parsePaymentLink(whole);
		const [, to = link.address, typed = ''] = link.amount ? [] : (LINE.exec(whole.trim()) ?? []);
		if (!link.amount && !typed) return { line, text: text.noAmount };
		const amount = link.amount ?? parseAmount(typed);
		if (amount === null || toUnits(amount) === 0n) {
			return { line, text: text.badAmount(typed || '0', `12${settings.stored.decimal}5`) };
		}
		try {
			return { to, ...(await readReceiver(to)), amount };
		} catch {
			return { line, text: text.nobody(to) };
		}
	});
	const all = await Promise.all(read);
	return {
		payees: all.filter((entry): entry is Payee => !!entry && 'address' in entry),
		problems: all.filter((entry): entry is Problem => !!entry && 'line' in entry)
	};
}
