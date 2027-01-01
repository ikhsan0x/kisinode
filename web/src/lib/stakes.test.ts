import { describe, expect, test } from 'bun:test';
import { toUnits } from './format';
import type { StakedView, StakesView } from './node/types';
import { claimable, dailyReward, spread, totalStake, waitDays, yearlyPercent } from './stakes';

const validator = (address: string, stake: string, commission = 0, votes = 1) =>
	({ address, stake, commission, votes }) as StakedView;
const stakes = (validators: StakedView[], change: Partial<StakesView> = {}) =>
	({ validators, rewardsFrom: 1, dailyRewards: '100', unbondingSeconds: 604_800, ...change }) as StakesView;

test('spreading stake loses nothing', () => {
	for (const amount of ['10', '0.000000000000000001', '100.000000000000000007']) {
		const parts = spread(amount, ['a', 'b', 'c']);
		expect(parts.reduce((sum, [, part]) => sum + toUnits(part), 0n)).toBe(toUnits(amount));
	}
	expect(spread('10', [])).toEqual([]);
});

describe('rewards', () => {
	const view = stakes([validator('a', '300', 10), validator('b', '100'), validator('c', '600', 0, 0)]);

	test('are shares of those who vote, without the commission', () => {
		expect(dailyReward(view, [['a', '100']])).toBe('22.5');
		expect(dailyReward(view, [['b', '100']])).toBe('25');
		expect(dailyReward(view, [['a', '100'], ['b', '100']])).toBe('47.5');
	});

	test('are nothing at a validator that does not vote, or that nobody knows', () => {
		expect(dailyReward(view, [['c', '600']])).toBe('0');
		expect(dailyReward(view, [['x', '600']])).toBe('0');
		expect(yearlyPercent(view, view.validators[2])).toBe(0);
	});

	test('get smaller through the new stake itself', () => {
		expect(dailyReward(view, [['b', '100']], true)).toBe('20');
	});

	test('of one year fit to those of one day', () => {
		// 100 of 400 KISI a day
		expect(yearlyPercent(view, view.validators[1])).toBe(9125);
		expect(yearlyPercent(view, view.validators[0])).toBe(8212.5);
		// 90% of three quarters and all of one quarter
		expect(yearlyPercent(view)).toBe(8440.62);
	});

	test('do not exist before the first election', () => {
		expect(yearlyPercent(stakes([validator('a', '5')], { rewardsFrom: null }))).toBe(0);
		expect(yearlyPercent(stakes([]))).toBe(0);
		expect(dailyReward(stakes([]), [['a', '1']])).toBe('0');
	});
});

test('only stake that has waited long enough can be claimed', () => {
	const own = (unbonding: [string, number | null][]) =>
		({ own: { delegations: [], unbonding: unbonding.map(([amount, ready]) => ({ validator: 'a', amount, ready })) } }) as unknown as StakesView;
	expect(claimable(own([['5', 99]]))).toBeNull();
	expect(claimable(own([['5', 99], ['1.5', null], ['2', null]]))).toBe('3.5');
	expect(claimable(null)).toBeNull();
});

test('all stake counts, whoever votes', () => {
	expect(totalStake(stakes([validator('a', '1.5'), validator('b', '2', 0, 0)]))).toBe('3.5');
	expect(waitDays(null)).toBe(7);
	expect(waitDays(stakes([], { unbondingSeconds: 60 }))).toBe(1);
});
