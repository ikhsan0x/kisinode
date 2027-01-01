<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import ActivityTable from '#lib/desktop/ActivityTable.svelte';
	import BlockTable from '#lib/desktop/BlockTable.svelte';
	import HourlyChart, { hourly } from '#lib/desktop/HourlyChart.svelte';
	import NodePanel from '#lib/desktop/overview/NodePanel.svelte';
	import OwnedPanel from '#lib/desktop/overview/OwnedPanel.svelte';
	import SessionPanel from '#lib/desktop/overview/SessionPanel.svelte';
	import StakingPanel from '#lib/desktop/overview/StakingPanel.svelte';
	import Panel from '#lib/desktop/Panel.svelte';
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as texts from '#lib/desktop/texts/overview.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import WaitsForYou from '#lib/kit/ui/shared/WaitsForYou.svelte';
	import { latest } from '#lib/latest.svelte.ts';
	import BackupHint from '#lib/ui/BackupHint.svelte';
	import EmptyWallet from '#lib/ui/EmptyWallet.svelte';
	import Page from '#lib/ui/Page.svelte';
	import { here } from '#lib/view.ts';

	const TRANSACTIONS = 6;
	const BLOCKS = 5;

	const text = $derived(pick(texts));
	const status = $derived(app.status);
	const blocks = latest(() => app.call('blocks', Number.MAX_SAFE_INTEGER, BLOCKS), { timed: false });
	const stats = hourly();
</script>

{#snippet all()}<a class="link" href={here('/history')}>{text.allActivity}</a>{/snippet}
{#snippet explorer()}<a class="link" href={here('/explore')}>{text.explorer}</a>{/snippet}

<Page title={text.title} wide>
	<BackupHint />
	{#if app.kit}<WaitsForYou />{/if}
	<div class="flow">
		<OwnedPanel flex="3 1 460px" />
		<NodePanel flex="2 1 320px" />
	</div>
	<div class="flow middle">
		<Panel title={text.activity} aside={app.history.length > 0 ? all : undefined} flex="5 1 var(--activity)">
			{#if app.history.length > 0}
				<ActivityTable transactions={app.history.slice(0, TRANSACTIONS)} />
			{:else if status && !status.syncing}
				<div class="empty"><EmptyWallet /></div>
			{:else}
				<p class="muted">{t().history.empty}</p>
			{/if}
		</Panel>
		{#if status?.staking || status?.stakingFrom}<StakingPanel flex="1 1 240px" />{/if}
		{#if status?.sessions}<SessionPanel flex="1 1 240px" />{/if}
	</div>
	<div class="flow">
		<Panel title={text.blocks} aside={explorer} flex="3 1 460px">
			{#if blocks.value?.length}
				<BlockTable blocks={blocks.value} />
			{:else if blocks.value}
				<p class="muted">{t().explore.empty}</p>
			{/if}
		</Panel>
		{#if stats.value !== null}<HourlyChart stats={stats.value} scoped flex="2 1 320px" />{/if}
	</div>
</Page>

<style>
	.middle {
		--activity: 590px;
	}

	.empty {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 14px;
	}

	/* A row of its own, unless all three fit next to each other */
	@media (max-width: 1381px) {
		.middle {
			--activity: 100%;
		}
	}
</style>
