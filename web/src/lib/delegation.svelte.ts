import { SvelteSet } from 'svelte/reactivity';
import { app } from './app.svelte';
import { parseAmount, toUnits } from './format';
import { latest } from './latest.svelte';
import { settings } from './settings.svelte';
import { MAX_TARGETS, active, dailyReward, spread } from './stakes';

/** Stake that somebody is about to delegate: how much, and to whom in equal parts. */
export class Delegation {
	/** The amount as the user has typed it. */
	typed = $state('');
	private latest = latest(() => app.call('stakes'), { timed: false });
	readonly stakes = $derived(this.latest.value);
	readonly validators = $derived(this.stakes?.validators ?? []);
	/** Those that the user has switched on or off. */
	private changed = new SvelteSet<string>();
	private readonly usual = $derived.by(() => {
		if (!this.stakes) return new Set<string>();
		const all = active(this.stakes).map(({ address }) => address);
		return new Set(this.wanted ? [this.wanted] : all.slice(0, MAX_TARGETS));
	});
	readonly chosen = $derived(
		this.validators
			.map(({ address }) => address)
			.filter((address) => this.usual.has(address) !== this.changed.has(address))
			.sort()
	);

	readonly amount = $derived(parseAmount(this.typed));
	readonly max = $derived(app.status?.maxStake ?? '0');
	readonly missing = $derived(this.amount !== null && toUnits(this.amount) > toUnits(this.max));
	readonly parts = $derived(this.amount === null ? [] : spread(this.amount, this.chosen));
	readonly tooSmall = $derived(this.parts.some(([, part]) => toUnits(part) < toUnits('1')));
	readonly daily = $derived(
		this.stakes && this.parts.length > 0 ? dailyReward(this.stakes, this.parts, true) : '0'
	);
	readonly ready = $derived(
		this.amount !== null &&
			toUnits(this.amount) > 0n &&
			!this.missing &&
			!this.tooSmall &&
			this.chosen.length > 0 &&
			this.chosen.length <= MAX_TARGETS &&
			!!app.status?.staking &&
			!app.status.syncing
	);

	/** `wanted` is the only validator that is chosen at first, if the user comes from it. */
	constructor(private wanted: string | null) {}

	partOf(validator: string): string | undefined {
		return this.parts.find(([address]) => address === validator)?.[1];
	}

	toggle(validator: string): void {
		if (!this.changed.delete(validator)) this.changed.add(validator);
	}

	useAll(): void {
		this.typed = this.max.replace('.', settings.stored.decimal);
	}
}
