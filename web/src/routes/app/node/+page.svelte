<script lang="ts">
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import { formatDuration, formatInteger } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import Group from '#lib/ui/Group.svelte';
	import Hexagon from '#lib/ui/Hexagon.svelte';
	import Lattice from '#lib/ui/Lattice.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
	import Tiles from '#lib/ui/Tiles.svelte';

	const ROWS = 6;
	const status = $derived(app.status);
	const latencies = $derived(new Map(status?.latencies));
	const minutes = $derived(Math.round((ROWS * 13 * (status?.slotSeconds ?? 6)) / 60));
</script>

<Page title={t().node.title} tab="node">
	<section class="card stack">
		<div class="head">
			<h2>
				{#if status?.syncing}
					{t().home.catchingUp}
				{:else if status?.peers}
					{t().node.synced}
				{:else}
					{t().home.nodeSearching}
				{/if}
			</h2>
			<span class="small muted">{t().node.minutes(minutes)}</span>
		</div>
		<Lattice slots={app.slots} rows={ROWS} />
		<p class="legend small muted">
			<span><Hexagon kind="b" />{t().home.block}</span>
			<span><Hexagon kind="m" />{t().home.mine}</span>
			<span><Hexagon kind="-" />{t().home.emptySlot}</span>
		</p>
	</section>
	{#if status}
		<Tiles
			columns={2}
			tiles={[
				{ value: formatInteger(status.height), label: t().node.latest },
				{
					value: formatInteger(Math.max(0, status.height - status.firstBlock + 1)),
					label: t().node.kept
				},
				{ value: formatDuration(app.now - app.startedAt), label: t().node.running },
				{ value: t().node.roleValue, label: t().node.role, href: resolve('/app/validator') }
			]}
		/>
	{/if}
	{#if app.links.length > 0}
		{#snippet aside()}<a href={resolve('/app/peta')}>{t().map.title}</a>{/snippet}
		<Group title={t().node.connections(app.links.length)} {aside}>
			{#each app.links as link (link.peer)}
				<Row
					icon={link.kind === 'server' ? 'node' : 'globe'}
					label={link.name ?? t().node.browser}
					note={t().node.since(formatDuration(app.now - link.since / 1000))}
					value={latencies.has(link.peer) ? `${latencies.get(link.peer)} ms` : '…'}
				/>
			{/each}
		</Group>
		<p class="small muted">{t().node.latency}</p>
	{:else}
		<p class="muted">{t().node.none}</p>
	{/if}
	<Note icon="shield">{t().node.note}</Note>
</Page>

<style>
	.head {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
	}

	h2 {
		font-size: 15px;
		font-weight: 600;
	}

	.legend {
		display: flex;
		flex-wrap: wrap;
		gap: 2px 14px;
	}

	.legend span {
		display: flex;
		align-items: center;
		gap: 5px;
	}
</style>
