<script lang="ts">
	import { formatAmount, formatPercent, yearly } from './format';
	import { settings, t } from './texts.svelte';
	import type { Action, State } from './types';

	interface Props {
		state: State;
		validator: NonNullable<State['validator']>;
		/** Only what matters most, with the rest one page further. */
		short?: boolean;
		onact: (kind: Action['kind']) => void;
	}

	let { state, validator, short = false, onact }: Props = $props();

	const locale = $derived(settings.language);
	const kisi = (units: string | bigint) => `${formatAmount(units, locale)} KISI`;
	const { staking } = $derived(state);
	const earns = $derived(validator.votesPercent > 0 && staking.rewardsFrom !== null && BigInt(staking.activeStake) > 0n);
	/** The own part of the rewards, and the commission on the part of the others. */
	const daily = $derived.by(() => {
		if (!earns) return 0n;
		const [all, own] = [BigInt(validator.stake), BigInt(validator.own)];
		const counted = own * 100n + (all - own) * BigInt(validator.commission);
		return (BigInt(staking.dailyRewards) * counted) / BigInt(staking.activeStake) / 100n;
	});
	const apr = $derived(earns ? yearly(staking.dailyRewards, staking.activeStake, validator.commission) : 0);
	const ready = $derived(state.unbonding.some(({ ready }) => ready <= state.now));
	const busy = $derived(state.last?.state === 'waiting');
</script>

<h2>{short ? t().stake.title : t().stake.all}</h2>
<dl class="facts">
	<div>
		<dt>{t().stake.own}</dt>
		<dd>{kisi(validator.own)}</dd>
	</div>
	<div>
		<dt>{t().stake.others}</dt>
		<dd>{kisi(BigInt(validator.stake) - BigInt(validator.own))}</dd>
	</div>
	<div>
		<dt>{t().stake.daily}<br /><span class="small">{t().stake.dailyNote}</span></dt>
		<dd class="earns">{kisi(daily)}</dd>
	</div>
	{#if !short}
		<div>
			<dt>{t().stake.votes}</dt>
			<dd>{formatPercent(validator.votesPercent / 100, locale, 2)}</dd>
		</div>
		<div>
			<dt>{t().stake.commission}</dt>
			<dd>{formatPercent(validator.commission / 100, locale)}</dd>
		</div>
		<div>
			<dt>{t().stake.apr}</dt>
			<dd>{formatPercent(apr, locale)}</dd>
		</div>
	{/if}
	<div>
		<dt>{t().stake.wallet}</dt>
		<dd>{kisi(state.wallet?.balance ?? '0')}</dd>
	</div>
</dl>
<div class="buttons">
	<button class={['button', { quiet: short && ready }]} disabled={busy || state.phase === 'banned'} onclick={() => onact('add')}>
		{t().stake.add}
	</button>
	<button class="button quiet" disabled={busy || validator.own === '0'} onclick={() => onact('withdraw')}>
		{t().stake.withdraw}
	</button>
</div>
{#if short && ready}
	<button class="button claim" disabled={busy} onclick={() => onact('claim')}>{t().stake.claim}</button>
{/if}

<style>
	.earns {
		color: var(--green);
	}

	.buttons {
		display: grid;
		max-width: 420px;
		margin-top: 14px;
		grid-template-columns: 1fr 1fr;
		gap: 10px;
	}

	.button {
		width: 100%;
		padding: 0 10px;
	}

	.claim {
		max-width: 420px;
		margin-top: 12px;
	}
</style>
