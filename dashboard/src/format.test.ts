import { expect, test } from 'bun:test';
import { byDay, formatAmount, isNewer, parseAmount, plainAmount, yearly } from './format';

const KISI = 10n ** 18n;

test('reads amounts with a point or a comma', () => {
	expect(parseAmount('1000')).toBe(1000n * KISI);
	expect(parseAmount(' 1,5 ')).toBe((3n * KISI) / 2n);
	expect(parseAmount('0.000000000000000001')).toBe(1n);
	for (const wrong of ['', '-1', '1.', '.5', '1.000,5', '1e3', '0.0000000000000000001', '1 000']) {
		expect(parseAmount(wrong)).toBeNull();
	}
});

test('never shows more than there is', () => {
	expect(formatAmount(1_999_999n * (KISI / 1000n), 'en')).toBe('1,999.99');
	expect(formatAmount(1010n * KISI, 'id')).toBe('1.010');
	expect(formatAmount('1', 'id')).toBe('0');
});

test('a field gets the exact amount back', () => {
	for (const units of [0n, 1n, KISI, 123_456_789n, 1010n * KISI + 5n]) {
		for (const locale of ['en', 'id']) expect(parseAmount(plainAmount(units, locale))).toBe(units);
	}
});

test('compares versions as numbers', () => {
	expect(isNewer('0.10.0', '0.9.9')).toBe(true);
	expect(isNewer('0.1.0', '0.1.0')).toBe(false);
	expect(isNewer('0.1.9', '0.2.0')).toBe(false);
	expect(isNewer('<b>9.9.9</b>', '0.1.0')).toBe(false);
});

test('what stake earns in a year', () => {
	expect(yearly(String(KISI), String(365n * KISI), 0)).toBe(1);
	expect(yearly(String(KISI), String(365n * KISI), 5)).toBe(0.95);
	expect(yearly('1', '0', 5)).toBe(0);
});

test('every hour is in one day', () => {
	const days = byDay('-01?'.repeat(42), 1_800_000_000, 3600);
	expect(days.flat().length).toBe(168);
	expect(days.length).toBeLessThanOrEqual(8);
	expect(days.at(-1)!.at(-1)).toEqual({ start: 1_800_000_000, seen: '?' });
});
