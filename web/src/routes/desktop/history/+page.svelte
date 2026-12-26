<script lang="ts">
	import { goes, type Direction } from '#lib/activity.ts';
	import { app } from '#lib/app.svelte.ts';
	import { saveCsv } from '#lib/csv.ts';
	import ActivityTable from '#lib/desktop/ActivityTable.svelte';
	import WalletTabs from '#lib/desktop/WalletTabs.svelte';
	import { fileName, matches, rowsOf } from '#lib/desktop/activity.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as texts from '#lib/desktop/texts/wallet.ts';
	import { formatDay } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import Choice from '#lib/ui/Choice.svelte';
	import ExplorerLink from '#lib/ui/ExplorerLink.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';

	const PAGE = 50;

	const text = $derived(pick(texts).table);
	let direction = $state<Direction>('all');
	let query = $state('');
	let limit = $state(PAGE);

	const matching = $derived(
		app.history.filter(
			(tx) => goes(tx, direction, app.address) && (!query || matches(tx, app.address, query))
		)
	);
</script>

<Page title={pick(texts).title} wide>
	<WalletTabs />
	<section class="panel">
		<div class="tools">
			<div class="choice">
				<Choice
					label={t().history.title}
					value={direction}
					onchange={(value) => (direction = value)}
					options={[
						{ value: 'all', label: t().common.all },
						{ value: 'in', label: t().history.in },
						{ value: 'out', label: t().history.out }
					]}
				/>
			</div>
			<input
				class="field"
				type="search"
				aria-label={text.search}
				placeholder={text.search}
				bind:value={query}
			/>
			<button
				class="button quiet fit"
				type="button"
				disabled={matching.length === 0}
				onclick={() => saveCsv(fileName(), rowsOf(matching, app.address))}>{text.export}</button
			>
		</div>
		{#if matching.length > 0}
			<ActivityTable transactions={matching.slice(0, limit)} full />
		{:else}
			<p class="muted">{app.history.length > 0 ? text.none : t().history.empty}</p>
		{/if}
		{#if matching.length > limit}
			<button class="button quiet fit more" type="button" onclick={() => (limit += PAGE)}>
				{t().explore.more}
			</button>
		{/if}
	</section>
	{#if app.status?.knownFrom}
		<div class="older">
			<Note>{t().history.knownFrom(formatDay(app.status.knownFrom, app.now))}</Note>
			<div><ExplorerLink path="/address/{app.address}" /></div>
		</div>
	{/if}
</Page>

<style>
	.tools {
		display: flex;
		flex-wrap: wrap;
		gap: 12px;
		margin-bottom: 18px;
	}

	.choice {
		flex: 0 1 280px;
	}

	.field {
		flex: 1 1 200px;
		width: auto;
	}

	.more {
		margin-top: 14px;
	}

	.older {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 24px;
	}

	.older div {
		flex: none;
	}
</style>
