<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import BlockTable from '#lib/desktop/BlockTable.svelte';
	import ExploreTabs from '#lib/desktop/explorer/ExploreTabs.svelte';
	import Panel from '#lib/desktop/Panel.svelte';
	import * as texts from '#lib/desktop/texts/explorer.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { formatAgo, formatInteger } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { kisiscan } from '#lib/kisiscan.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import Lattice from '#lib/ui/Lattice.svelte';
	import Page from '#lib/ui/Page.svelte';

	const PAGE = 25;
	const ROWS = 3;
	const COLUMNS = 60;
	const SLOTS = ROWS * COLUMNS;

	let limit = $state(PAGE);
	let pointed = $state<number>();

	const text = $derived(pick(texts));
	const status = $derived(app.status);
	// Enough for every slot of the lattice, and one more than the table shows
	const wanted = $derived(Math.max(SLOTS, limit + 1));
	const blocks = latest(() => app.call('blocks', Number.MAX_SAFE_INTEGER, wanted), { timed: false });
	const found = $derived(blocks.value?.find(({ height }) => height === pointed));
</script>

{#snippet history()}
	{#if kisiscan.site}
		<a class="link" href="{kisiscan.site}/blocks" target="_blank" rel="noreferrer">{text.history}</a>
	{/if}
{/snippet}

<Page title={text.title} wide>
	<ExploreTabs />
	<Panel>
		<Lattice
			slots={app.slots}
			rows={ROWS}
			columns={COLUMNS}
			newest={status?.height}
			onpoint={(height) => (pointed = height)}
		/>
		<p class="small muted numeric caption">
			{#if pointed === undefined}
				{text.slots(SLOTS)}
			{:else}
				<b>{t().block.title(formatInteger(pointed))}</b>
				{#if found}
					· {formatAgo(found.time, app.now)} · {t().explore.transactions(found.transactions)}
				{/if}
			{/if}
		</p>
	</Panel>
	<Panel title={text.blocks} aside={history}>
		{#if blocks.value?.length}
			<BlockTable blocks={blocks.value.slice(0, limit)} full />
			{#if blocks.value.length > limit}
				<button class="button quiet fit small more" type="button" onclick={() => (limit += PAGE)}>
					{t().explore.more}
				</button>
			{:else}
				<p class="small muted more">{t().explore.onlyRecent}</p>
			{/if}
		{:else if blocks.value}
			<p class="muted">{t().explore.empty}</p>
		{/if}
	</Panel>
</Page>

<style>
	.caption {
		margin-top: 8px;
	}

	b {
		color: var(--text);
		font-weight: 600;
	}

	.more {
		margin-top: 14px;
	}
</style>
