<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, formatDuration, formatYearly } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { dailyReward, yearlyPercent } from '#lib/stakes.ts';
	import Fact from '#lib/ui/Fact.svelte';
	import StakingSoon from '#lib/ui/StakingSoon.svelte';
	import { here } from '#lib/view.ts';
	import Facts from '../Facts.svelte';
	import Panel from '../Panel.svelte';
	import { pick } from '../texts/index.ts';
	import * as texts from '../texts/overview.ts';

	let { flex }: { flex?: string } = $props();

	const text = $derived(pick(texts));
	const status = $derived(app.status);
	const stakes = latest(() => app.call('stakes'), { timed: false });
	const paying = $derived(stakes.value?.rewardsFrom ? stakes.value : null);
	const nextIn = $derived((paying?.nextPeriod ?? 0) - app.now);
	const shown = (amount: string, decimals?: number) =>
		settings.stored.hideBalance ? '••••••' : `${formatAmount(amount, decimals)} KISI`;
</script>

{#snippet aside()}<a class="link" href={here('/stake')}>{text.open}</a>{/snippet}

<Panel title={text.staking} {aside} {flex}>
	{#if paying}
		<p class="apr percent numeric">{formatYearly(yearlyPercent(paying))}</p>
		<p class="small muted note">{text.apr}</p>
	{:else}
		<StakingSoon stakes={stakes.value} />
	{/if}
	{#if status?.staking}
		<Facts>
			<Fact label={text.yours}>{shown(status.delegated)}</Fact>
			{#if paying}
				<Fact label={text.perDay}>
					{shown(dailyReward(paying, paying.own.delegations), 2)}
				</Fact>
				<Fact label={t().stake.next}>
					{nextIn > 0 ? t().stake.nextIn(formatDuration(nextIn)) : t().stake.nextSoon}
				</Fact>
			{/if}
		</Facts>
		<div class="buttons">
			<a class="button quiet fit" href={here('/stake/delegate')}>{t().stake.delegate}</a>
			{#if status.delegated !== '0'}
				<a class="button quiet fit" href={here('/stake')}>{t().stake.withdraw}</a>
			{/if}
		</div>
	{/if}
</Panel>

<style>
	.percent {
		font-size: 30px;
		font-weight: 700;
		line-height: 1.2;
	}

	.note {
		margin-bottom: 4px;
	}

	.buttons {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
		margin-top: 10px;
	}

	.buttons a {
		flex: 1;
	}
</style>
