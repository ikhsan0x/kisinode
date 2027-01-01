/** Reads the numbers that people type into the forms of tokens. */
import { parseAmount } from '../format';
import { settings } from '../settings.svelte';

/** An amount, maybe with its thousands grouped such as `1,000,000`. `null` if it is none. */
export function readAmount(text: string): string | null {
	const group = settings.stored.decimal === ',' ? '.' : ',';
	const typed = text.trim().replaceAll(' ', '');
	const grouped = new RegExp(`^\\d{1,3}([${group}]\\d{3})+([${settings.stored.decimal}]\\d*)?$`);
	return parseAmount(grouped.test(typed) ? typed.replaceAll(group, '') : typed);
}

/** A whole number. `null` if it is none. */
export function readCount(text: string): bigint | null {
	const amount = readAmount(text);
	return amount === null || amount.includes('.') ? null : BigInt(amount);
}
