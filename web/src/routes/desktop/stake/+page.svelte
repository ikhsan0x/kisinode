<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import OwnStake from '#lib/desktop/OwnStake.svelte';
	import OwnValidator from '#lib/desktop/OwnValidator.svelte';
	import Panel from '#lib/desktop/Panel.svelte';
	import ValidatorsTable from '#lib/desktop/ValidatorsTable.svelte';
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as texts from '#lib/desktop/texts/staking.ts';
	import { formatAmount, formatDuration, formatInteger, formatYearly } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import {
		MAX_VALIDATORS,
		active,
		dailyReward,
		totalStake,
		yearlyPercent
	} from '#lib/stakes.ts';
	import Page from '#lib/ui/Page.svelte';
	import StakingHelp from '#lib/ui/StakingHelp.svelte';
	import StakingSoon from '#lib/ui/StakingSoon.svelte';
	import Tiles from '#lib/ui/Tiles.svelte';

	const text = $derived(pick(texts));
	const stakes = latest(() => app.call('stakes'), { timed: false });
	const paying = $derived(stakes.value?.rewardsFrom ? stakes.value : null);
	const hidden = $derived(settings.stored.hideBalance);
	const daily = $derived(paying ? dailyReward(paying, paying.own.delegations) : '0');
	const nextIn = $derived((stakes.value?.nextPeriod ?? 0) - app.now);
</script>

{#snippet places()}
	{#if stakes.value}
		<span class="small muted">
			{text.places(active(stakes.value).length, MAX_VALIDATORS)}
		</span>
	{/if}
{/snippet}

<Page title={text.title} wide>
	<StakingSoon stakes={stakes.value} />
	{#if paying}
		<Tiles
			columns={4}
			tiles={[
				{
					label: t().stake.apr,
					value: formatYearly(yearlyPercent(paying)),
					earns: true,
					note: text.aprNote
				},
				{
					label: t().stake.mine,
					value: hidden ? '••••••' : `${formatAmount(app.status?.delegated ?? '0', 2)} KISI`,
					note: daily !== '0' && !hidden ? text.daily(formatAmount(daily, 2)) : undefined
				},
				{
					label: t().stake.next,
					value: nextIn > 0 ? t().stake.nextIn(formatDuration(nextIn)) : t().stake.nextSoon,
					note: t().stake.nextNote
				},
				{
					label: t().stake.total,
					value: formatAmount(totalStake(paying), 0),
					note: t().stake.totalNote(formatInteger(active(paying).length))
				}
			]}
		/>
	{/if}
	{#if app.status?.staking}
		<div class="columns">
			<OwnStake stakes={stakes.value} />
			<OwnValidator stakes={stakes.value} />
		</div>
	{/if}
	<Panel title={text.all} aside={places}><ValidatorsTable stakes={stakes.value} /></Panel>
	<section class="panel help"><StakingHelp stakes={stakes.value} title={text.how} /></section>
</Page>

<style>
	.columns {
		--columns: minmax(0, 2.17fr) minmax(300px, 1fr);
	}

	.help {
		padding-block: 4px;
	}

	.help > :global(* + *) {
		border-top: 1px solid var(--line);
	}
</style>
