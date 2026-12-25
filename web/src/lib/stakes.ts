/** Numbers about stakes. Amounts are strings in KISI, and never become JavaScript
 * numbers. */
import { fromUnits, toUnits } from './format';
import type { StakedView, StakesView } from './node/types';

/** One account can have stakes at this many validators. */
export const MAX_TARGETS = 16;

/** Whoever decides now. Before the first election, everybody who could. */
export function active(stakes: StakesView): StakedView[] {
	const voting = stakes.validators.filter(({ votes }) => votes > 0);
	return voting.length > 0 && stakes.rewardsFrom !== null ? voting : stakes.validators;
}

/** What these stakes earn on one day, about. Pass `extra` if they are not part of the
 * validators yet. */
export function dailyReward(
	stakes: StakesView,
	delegations: [validator: string, amount: string][],
	extra = false
): string {
	const added = extra ? delegations.map(([, amount]) => toUnits(amount)) : [];
	const all = active(stakes).map(({ stake }) => toUnits(stake));
	const total = [...all, ...added].reduce((sum, units) => sum + units, 0n);
	if (total === 0n) return '0';
	let sum = 0n;
	for (const [address, amount] of delegations) {
		const validator = active(stakes).find((other) => other.address === address);
		if (!validator) continue;
		const kept = BigInt(100 - validator.commission);
		sum += (toUnits(stakes.dailyRewards) * toUnits(amount) * kept) / total / 100n;
	}
	return fromUnits(sum);
}

/** Equal parts for everybody. What cannot be divided goes to the first one. */
export function spread(amount: string, validators: string[]): [validator: string, amount: string][] {
	const count = BigInt(validators.length);
	if (count === 0n) return [];
	const units = toUnits(amount);
	return validators.map((address, i) => [
		address,
		fromUnits(units / count + (i === 0 ? units % count : 0n))
	]);
}

/** Everything that is delegated to anybody. */
export function totalStake({ validators }: StakesView): string {
	return fromUnits(validators.reduce((sum, { stake }) => sum + toUnits(stake), 0n));
}
