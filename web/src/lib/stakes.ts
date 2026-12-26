/** Numbers about stakes. Amounts are strings in KISI, and never become JavaScript
 * numbers. */
import { fromUnits, toUnits } from './format';
import type { StakedView, StakesView } from './node/types';

/** One account can have stakes at this many validators. */
export const MAX_TARGETS = 16;

/** So many are elected for each period, see docs/STAKING.md. */
export const MAX_VALIDATORS = 16;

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

/** What stake earns in one year, in percent, if nothing changes and without counting the
 * rewards on rewards. For everybody together, or at one validator. Another `total` tells
 * what it would be with that much stake. */
export function yearlyPercent(
	stakes: StakesView,
	validator?: StakedView,
	total = sumOf(active(stakes))
): number {
	const units = toUnits(total);
	if (stakes.rewardsFrom === null || units === 0n) return 0;
	// Whoever does not vote gets nothing
	if (validator && validator.votes === 0) return 0;
	const kept = validator ? BigInt(100 - validator.commission) * 100n : averageKept(stakes);
	return Number((toUnits(stakes.dailyRewards) * 365n * kept) / units) / 100;
}

/** Share of the rewards that delegators get on average, in hundredths of a percent. */
function averageKept(stakes: StakesView): bigint {
	const voting = active(stakes);
	const total = toUnits(sumOf(voting));
	const kept = voting.map(({ stake, commission }) => toUnits(stake) * BigInt(100 - commission));
	return total === 0n ? 0n : (kept.reduce((sum, part) => sum + part, 0n) * 100n) / total;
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
	return sumOf(validators);
}

function sumOf(validators: StakedView[]): string {
	return fromUnits(validators.reduce((sum, { stake }) => sum + toUnits(stake), 0n));
}

/** Days until stake that is taken back can be claimed. */
export const waitDays = (stakes: StakesView | null | undefined): number =>
	Math.max(1, Math.round((stakes?.unbondingSeconds ?? 604_800) / 86_400));

/** What has waited long enough, all together. `null` if nothing has. */
export function claimable(stakes: StakesView | null | undefined): string | null {
	const ready = (stakes?.own.unbonding ?? []).filter((entry) => entry.ready === null);
	if (ready.length === 0) return null;
	return fromUnits(ready.reduce((sum, { amount }) => sum + toUnits(amount), 0n));
}
