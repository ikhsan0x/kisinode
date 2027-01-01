import { beforeEach, describe, expect, test } from 'bun:test';
import { address, freshSettings } from '../../scripts/fake-node';
import {
	cleanAmount,
	formatAmount,
	formatCost,
	formatUptime,
	fromUnits,
	looksLikeKisi,
	movedBy,
	movementOf,
	parseAmount,
	parsePaymentLink,
	paymentLink,
	shortAddress,
	tipOf,
	toUnits,
	visible
} from './format';
import type { TransactionView } from './node/types';

const ONE = 10n ** 18n;
const [me, other, third] = ['1', '2', '3'].map(address);

beforeEach(() => void freshSettings());

describe('units', () => {
	test('there and back loses nothing', () => {
		const amounts = [0n, 1n, ONE - 1n, ONE, ONE + 1n, 1_000_000_000n * ONE, 2n ** 127n];
		for (const units of amounts) expect(toUnits(fromUnits(units))).toBe(units);
		for (const decimals of [0, 1, 6, 30]) {
			for (const units of amounts) expect(toUnits(fromUnits(units, decimals), decimals)).toBe(units);
		}
	});

	test('are exact where numbers of JavaScript are not', () => {
		expect(toUnits('900719925474099.300000000000000001')).toBe(900719925474099300000000000000001n);
		expect(fromUnits(1n)).toBe('0.000000000000000001');
		expect(fromUnits(25n, 0)).toBe('25');
	});

	test('never make an amount larger because it has too many decimals', () => {
		expect(() => toUnits('1.1234567', 6)).toThrow();
		expect(() => toUnits(`1.${'1'.repeat(19)}`)).toThrow();
		expect(() => toUnits('1.5', 0)).toThrow();
	});
});

describe('what people type', () => {
	test('is an amount only if it is complete', () => {
		for (const text of ['', '.', '1.', '.5', '1.2.3', '1e3', '-1', '1 000', '0x1', `1.${'1'.repeat(19)}`]) {
			expect(parseAmount(text)).toBeNull();
		}
		expect(parseAmount(' 007.50 ')).toBe('7.50');
		expect(parseAmount('0')).toBe('0');
	});

	test('never reads a separator of thousands as one of decimals', () => {
		expect(parseAmount('1,500')).toBeNull();
		freshSettings({ decimal: ',' });
		expect(parseAmount('1.500')).toBeNull();
		expect(parseAmount('1,5')).toBe('1.5');
	});

	test('is cleaned while typing', () => {
		expect(cleanAmount('a1b.2.3')).toBe('1.23');
		expect(cleanAmount('.5')).toBe('0.5');
		expect(cleanAmount('0012')).toBe('12');
		expect(cleanAmount(`1.${'1'.repeat(30)}`)).toBe(`1.${'1'.repeat(18)}`);
	});
});

describe('what people read', () => {
	test('shows no balance that is higher than the real one, and no fee that is lower', () => {
		expect(formatAmount('1.99999')).toBe('1.9999');
		expect(formatCost('1.00001')).toBe('1.0001');
		expect(formatCost('0.5')).toBe('0.5');
		expect(formatUptime(0.9999)).toBe('99.9%');
	});

	test('never shows a tiny amount as nothing', () => {
		expect(formatAmount('0.000000012')).toBe('0.00000001');
	});

	test('groups thousands in the way that was chosen', () => {
		expect(formatAmount('1234567.5')).toBe('1,234,567.5');
		freshSettings({ decimal: ',' });
		expect(formatAmount('1234567.5')).toBe('1.234.567,5');
	});

	test('names no tip for transactions that are free', () => {
		expect(tipOf('0', '0.000000001')).toBeNull();
		expect(tipOf('0.000000003', '0.000000001')).toBe('0.000000002');
	});
});

describe('payment links', () => {
	test('come back as they were', () => {
		expect(parsePaymentLink(paymentLink(me, '1.5'))).toEqual({ address: me, amount: '1.5' });
		expect(parsePaymentLink(paymentLink(me, null)).address).toBe(me);
	});

	test('with nonsense give no amount', () => {
		for (const amount of ['-1', '1e9', '1,5', `0.${'1'.repeat(19)}`]) {
			expect(parsePaymentLink(`kisi:${me}?amount=${amount}`).amount).toBeUndefined();
		}
	});
});

describe('what a transaction has moved', () => {
	const tx = (change: Partial<TransactionView>) =>
		({ kind: 'transfer', from: me, to: other, value: '5', tokens: [], steps: [], dispersed: null, returned: null, ...change }) as TransactionView;
	const token = { address: third, symbol: 'KOPI', decimals: 2 };

	test('depends on who looks', () => {
		expect(movementOf(tx({}), me)).toEqual({ amount: '5', symbol: 'KISI', incoming: false });
		expect(movementOf(tx({}), other)).toEqual({ amount: '5', symbol: 'KISI', incoming: true });
	});

	test('counts only the own part of a payment to many', () => {
		const payments = [[me, '100'], [third, '300'], [me, '50']];
		const many = tx({ from: other, dispersed: { token, payments } } as Partial<TransactionView>);
		expect(movementOf(many, me)).toEqual({ amount: '1.5', symbol: 'KOPI', incoming: true, token: third });
		expect(movementOf(many, other)).toEqual({ amount: '4.5', symbol: 'KOPI', incoming: false, token: third });
		const steps = [me, third, me].map((to, i) => ({ to, value: `${i + 1}`, selector: null, input: '' }));
		expect(movementOf(tx({ kind: 'batch', from: other, value: '6', steps }), me).amount).toBe('4');
	});

	test('names tokens instead of no KISI', () => {
		const tokens = [{ ...token, from: other, to: me, units: '250' }];
		const paid = tx({ kind: 'call', from: other, to: third, value: '0', tokens } as Partial<TransactionView>);
		expect(movementOf(paid, me)).toEqual({ amount: '2.5', symbol: 'KOPI', incoming: true, token: third });
		expect(movementOf(tx({ kind: 'call', value: '0' }), me).amount).toBeNull();
	});

	test('never looks like KISI if it is a token', () => {
		for (const symbol of ['KISI', 'kisi', 'K1SI', 'КІЅІ', 'ＫＩＳＩ', 'KIŚI', 'K.I.S.I', 'Kl$|']) {
			expect(looksLikeKisi(symbol), symbol).toBe(true);
			const tokens = [{ ...token, symbol, from: other, to: me, units: '250' }];
			const paid = tx({ kind: 'call', from: other, to: third, value: '0', tokens } as Partial<TransactionView>);
			expect(movedBy(paid, me).text).toBe(`2.5 ${symbol} (token ${shortAddress(third)})`);
		}
		for (const symbol of ['KOPI', 'KISIX', 'SI', '']) expect(looksLikeKisi(symbol), symbol).toBe(false);
	});

	test('is what came back from a stake', () => {
		expect(movementOf(tx({ kind: 'withdraw', value: '0', returned: '12' }), me)).toEqual({
			amount: '12',
			symbol: 'KISI',
			incoming: true
		});
	});
});

test('shows what nobody would see in a text that gets signed', () => {
	for (const text of ['Masuk ke game\nKode: 7', 'Dewi 👩‍🏫 👩🏽‍🏫 🏳️‍🌈', 'José, 東京, سلام']) expect(visible(text)).toBe(text);
	expect(visible('a\u202eb\u200bc\u2028d\ufeff')).toBe('a\\u202eb\\u200bc\\u2028d\\ufeff');
	expect(visible('a\u200db')).toBe('a\\u200db');
	expect(visible('x\u{e0041}')).toBe('x\\u{e0041}');
});
