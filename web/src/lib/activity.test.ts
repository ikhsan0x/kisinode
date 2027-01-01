import { beforeEach, describe, expect, test } from 'bun:test';
import { freshSettings } from '../../scripts/fake-node';
import { isNoise, isUnsigned, partyOf } from './activity';
import { describe as row, rowsOf } from './desktop/activity';
import type { TransactionView } from './node/types';

const [me, friend, stranger, contract] = ['m', 'f', 's', 'c'].map((letter) => `kisi${letter.repeat(30)}`);

beforeEach(() => freshSettings({ contacts: [{ name: 'Dewi', address: friend }] }));

/** A transaction of a contract that says it has moved a token. */
const claim = (signer: string, from: string, to: string, units = '0x64') =>
	({
		id: 'ab', kind: 'call', from: signer, to: contract, value: '0', time: 1, height: 1, fee: '1', sponsor: null,
		targets: [], steps: [], dispersed: null, returned: null, failed: false, selector: null,
		tokens: [{ address: contract, name: 'Kopi', symbol: 'KOPI', decimals: 2, from, to, units }]
	}) as unknown as TransactionView;

describe('what a token claims', () => {
	test('counts as sent only if the user has signed it', () => {
		const own = claim(me, me, friend);
		expect([isUnsigned(own, me), partyOf(own, me), row(own, me).who]).toEqual([false, friend, 'to Dewi']);
		const forged = claim(stranger, me, friend);
		expect([isUnsigned(forged, me), partyOf(forged, me)]).toEqual([true, stranger]);
		expect(row(forged, me).who).not.toContain('Dewi');
		expect(row(forged, me).what).not.toBe('Sent');
		expect(rowsOf([forged], me)[1]).not.toContain('Dewi');
	});

	test('does not decide who has paid', () => {
		expect(partyOf(claim(friend, friend, me), me)).toBe(friend);
		expect(partyOf(claim(stranger, friend, me), me)).toBe(stranger);
		// What somebody exchanges for a token comes from a contract
		expect(partyOf(claim(me, contract, me), me)).toBe(contract);
	});

	test('comes with the contract', () => {
		const paid = claim(friend, friend, me);
		expect(row(paid, me).token).toContain('…');
		const [titles, values] = rowsOf([paid], me);
		expect(titles).toHaveLength(values.length);
		expect(values.at(-1)).toBe(contract);
	});

	test('is left out if it only wants to be seen', () => {
		expect(isNoise(claim(stranger, me, friend, '0x0'), me)).toBe(true);
		expect(isNoise(claim(stranger, stranger, me, '0x0'), me)).toBe(true);
		expect(isNoise(claim(me, me, friend, '0x0'), me)).toBe(false);
		expect(isNoise(claim(stranger, me, friend), me)).toBe(false);
	});
});
