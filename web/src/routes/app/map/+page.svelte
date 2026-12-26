<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { kindsAt, loadPlaces, markerName, markersOn, type Area, type Marker } from '#lib/places.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import Choice from '#lib/ui/Choice.svelte';
	import NodeMap from '#lib/ui/NodeMap.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';

	/** Closer markers than this are merged, in pixels of the map. */
	const MIN_DISTANCE = 26;

	let chosenArea = $state<Area>();
	let selected = $state('');
	let scroller = $state<HTMLElement>();

	const places = loadPlaces();
	const area = $derived(chosenArea ?? places.area);
	const markers = $derived(markersOn(area, places.all ?? [], MIN_DISTANCE));
	const current = $derived(markers.find(({ key }) => key === selected) ?? markers.at(0));

	function select(marker: Marker) {
		selected = marker.key;
		scroller?.scrollTo({ left: marker.x - scroller.clientWidth / 2, behavior: 'smooth' });
	}
</script>

{#snippet actions()}
	<span class="total muted numeric">{t().map.count(places.total)}</span>
{/snippet}

<Page title={t().map.title} tab="map" {actions}>
	<Choice
		label={t().map.title}
		value={area}
		onchange={(value) => (chosenArea = value)}
		options={[
			{ value: 'indonesia', label: t().map.indonesia },
			{ value: 'world', label: t().map.world }
		]}
	/>
	<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
	<div class="scroller" bind:this={scroller} role="group" aria-label={t().map.label} tabindex="0">
		<NodeMap {area} {markers} {current} onselect={select} />
	</div>
	{#if current}
		<section class="card" role="status">
			<p class="place">{markerName(current)}</p>
			<p class="small muted numeric">
				{#each kindsAt(current) as { name, nodes } (name)}<span><b>{nodes}</b> {name}</span>{/each}
			</p>
		</section>
		<ul class="card">
			{#each markers as marker (marker.key)}
				<li>
					<button type="button" class={{ chosen: marker === current }} onclick={() => select(marker)}>
						{markerName(marker)}
						<span class="muted numeric">{t().map.nodes(marker.count)}</span>
					</button>
				</li>
			{/each}
		</ul>
	{:else if places.failed}
		<p class="muted">{t().map.failed}</p>
	{:else if places.all}
		<p class="muted">{t().map.empty}</p>
	{/if}
	{#if settings.stored.onMap}
		<Note icon="pin">{t().map.joined}</Note>
	{:else}
		<button class="button quiet" type="button" onclick={() => app.setOnMap(true)}>
			{t().map.join}
		</button>
	{/if}
	<Note icon="shield">{t().map.privacy}</Note>
</Page>

<style>
	.total {
		align-self: center;
		padding-right: 12px;
		font-size: 14px;
	}

	.scroller {
		margin: 0 -16px;
		overflow-x: auto;
		scrollbar-width: none;
	}

	.place {
		font-size: 17px;
		font-weight: 600;
	}

	.card span {
		margin-right: 12px;
	}

	b {
		color: var(--text);
	}

	ul.card {
		padding-block: 0;
	}

	li + li {
		border-top: 1px solid var(--line);
	}

	li button {
		display: flex;
		align-items: center;
		justify-content: space-between;
		width: 100%;
		min-height: 44px;
		font-weight: 500;
	}

	li span {
		margin: 0;
		font-weight: 400;
	}

	.chosen {
		color: var(--accent);
	}
</style>
