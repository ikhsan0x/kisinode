<script lang="ts">
	/** Where nodes are, and whether the one of the user is among them. */
	import { app } from '#lib/app.svelte.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import map from '#lib/map.json';
	import { kindsAt, loadPlaces, markerName, markersOn, type Area } from '#lib/places.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import Choice from '#lib/ui/Choice.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import NodeMap from '#lib/ui/NodeMap.svelte';
	import { here } from '#lib/view.ts';
	import Panel from '../Panel.svelte';
	import { pick } from '../texts/index.ts';
	import * as texts from '../texts/network.ts';

	/** Closer markers than this are merged, in pixels of the screen. */
	const MIN_DISTANCE = 30;

	let { flex }: { flex?: string } = $props();

	let area = $state<Area>('world');
	let selected = $state('');
	let width = $state(0);

	const text = $derived(pick(texts));
	const places = loadPlaces();
	const distance = $derived((MIN_DISTANCE * map[area].w) / Math.max(1, width));
	const markers = $derived(width > 0 ? markersOn(area, places.all ?? [], distance) : []);
	const current = $derived(markers.find(({ key }) => key === selected) ?? markers.at(0));
</script>

{#snippet aside()}
	<span class="small muted numeric count">{t().map.count(places.total)}</span>
	<div class="choice">
		<Choice
			label={t().map.title}
			value={area}
			onchange={(value) => (area = value)}
			options={[
				{ value: 'world', label: t().map.world },
				{ value: 'indonesia', label: t().map.indonesia }
			]}
		/>
	</div>
{/snippet}

<Panel title={text.map} {aside} {flex}>
	<div class="ground">
		<div bind:clientWidth={width}>
			<NodeMap {area} {markers} {current} onselect={({ key }) => (selected = key)} wide />
		</div>
	</div>
	<div class="foot">
		<p class="small numeric" role="status">
			{#if current}
				<b>{markerName(current)}</b>
				{#each kindsAt(current) as { name, nodes } (name)}<span class="muted">{nodes} {name}</span>{/each}
			{:else if places.failed}
				<span class="muted">{t().map.failed}</span>
			{:else if places.all}
				<span class="muted">{t().map.empty}</span>
			{/if}
		</p>
		{#if !settings.stored.onMap}
			<button class="button quiet fit small" type="button" onclick={() => app.setOnMap(true)}>
				<Icon name="pin" size={16} />{t().map.join}
			</button>
		{/if}
	</div>
	<p class="small muted">
		{#if settings.stored.onMap}{t().map.joined}{/if}
		{t().map.privacy}
		<a class="link" href={here('/settings')}>{text.mapSettings}</a>
	</p>
</Panel>

<style>
	.count {
		flex: 1;
	}

	.choice {
		width: 220px;
	}

	.choice :global(button) {
		min-height: 30px;
	}

	.foot {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 8px 16px;
	}

	.ground {
		margin-bottom: 12px;
		padding: 14px;
		border-radius: 10px;
		background: var(--ground);
	}

	.foot {
		min-height: 38px;
		margin-bottom: 6px;
	}

	.foot p {
		display: flex;
		flex-wrap: wrap;
		gap: 0 14px;
	}

	.link {
		font-size: inherit;
	}

	b {
		font-weight: 600;
	}
</style>
