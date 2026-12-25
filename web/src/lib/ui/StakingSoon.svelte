<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, formatClock, formatDay } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { StakesView } from '#lib/node/types.ts';
	import { totalStake } from '#lib/stakes.ts';
	import Note from './Note.svelte';

	/** Appears until there are rewards, and tells what is missing. */
	let { stakes }: { stakes: StakesView | null | undefined } = $props();

	const from = $derived(app.status?.stakingFrom);
</script>

{#if app.status && !app.status.staking}
	<Note>
		{from
			? t().stake.soon(formatDay(from, app.now), formatClock(from))
			: t().stake.unavailable}
	</Note>
{:else if stakes && stakes.rewardsFrom === null}
	<Note>
		{t().stake.notEnough(formatAmount(stakes.minTotalStake), formatAmount(totalStake(stakes), 0))}
	</Note>
{/if}
