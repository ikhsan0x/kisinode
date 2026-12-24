<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import map from '#lib/map.json';
	import type { Place } from '#lib/net/signal.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import Choice from '#lib/ui/Choice.svelte';
	import { hexagon } from '#lib/ui/hexagon.ts';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';

	const REFRESH_MS = 60_000;
	/** Time to appear on the map, or to leave it, after changing the setting. */
	const CHANGE_MS = 3_000;
	/** Closer markers than this are merged, in pixels of the map. */
	const MIN_DISTANCE = 26;

	let chosenView = $state<'indonesia' | 'world'>();
	let places = $state.raw<Place[]>();
	let failed = $state(false);
	let selected = $state('');
	let scroller = $state<HTMLElement>();

	const network = $derived(app.status?.network);

	$effect(() => {
		if (!network) return;
		// Turning the setting on or off moves the user on or off the map
		void settings.stored.onMap;
		const load = async () => {
			try {
				const response = await fetch(`/api/map?network=${network}`);
				if (!response.ok) throw new Error(String(response.status));
				places = (await response.json()) as Place[];
				failed = false;
			} catch {
				failed = true;
			}
		};
		void load();
		const again = setTimeout(load, CHANGE_MS);
		const timer = setInterval(load, REFRESH_MS);
		return () => {
			clearTimeout(again);
			clearInterval(timer);
		};
	});

	const count = (place: Place) => place.nodes.phone + place.nodes.web + place.nodes.server;
	const total = $derived((places ?? []).reduce((sum, place) => sum + count(place), 0));

	/** Starts with the world only if there is nothing to see in Indonesia. */
	const view = $derived.by(() => {
		if (chosenView) return chosenView;
		const elsewhere = places?.length && !places.some(({ country }) => country === 'ID');
		return elsewhere ? 'world' : 'indonesia';
	});

	interface Marker {
		key: string;
		x: number;
		y: number;
		/** The largest comes first and gives the name. */
		places: Place[];
		count: number;
	}

	const markers = $derived.by(() => {
		const area = map[view];
		const markers: Marker[] = [];
		const sorted = [...(places ?? [])].sort((a, b) => count(b) - count(a));
		for (const place of sorted) {
			const x = (place.longitude - area.lon0) * area.k;
			const y = (area.lat1 - place.latitude) * area.k;
			if (x < 0 || x > area.w || y < 0 || y > area.h) continue;
			const near = markers.find((other) => Math.hypot(other.x - x, other.y - y) < MIN_DISTANCE);
			if (near) {
				near.places.push(place);
				near.count += count(place);
			} else {
				const key = `${place.country}/${place.city}`;
				markers.push({ key, x, y, places: [place], count: count(place) });
			}
		}
		return markers;
	});
	const current = $derived(markers.find(({ key }) => key === selected) ?? markers.at(0));
	const kinds = $derived(
		(['phone', 'web', 'server'] as const).map((kind) => ({
			name: t().map[kind],
			nodes: current?.places.reduce((sum, place) => sum + place.nodes[kind], 0) ?? 0
		}))
	);

	const nameOf = (marker: Marker) =>
		marker.places.length > 1 ? t().map.around(marker.places[0].city) : marker.places[0].city;

	const size = (marker: Marker) => 24 + Math.min(12, Math.log2(marker.count) * 2);

	function select(marker: Marker) {
		selected = marker.key;
		scroller?.scrollTo({ left: marker.x - scroller.clientWidth / 2, behavior: 'smooth' });
	}
</script>

{#snippet actions()}
	<span class="total muted numeric">{t().map.count(total)}</span>
{/snippet}

<Page title={t().map.title} tab="map" {actions}>
	<Choice
		label={t().map.title}
		value={view}
		onchange={(value) => (chosenView = value)}
		options={[
			{ value: 'indonesia', label: t().map.indonesia },
			{ value: 'world', label: t().map.world }
		]}
	/>
	<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
	<div class="scroller" bind:this={scroller} role="group" aria-label={t().map.label} tabindex="0">
		<div class="map {view}" style:width="{map[view].w}px" style:height="{map[view].h}px">
			<svg viewBox="0 0 {map[view].w} {map[view].h}" aria-hidden="true">
				<path d={map[view].path} />
			</svg>
			{#each markers as marker (marker.key)}
				<button
					type="button"
					style:left="{marker.x}px"
					style:top="{marker.y}px"
					aria-pressed={marker === current}
					aria-label="{nameOf(marker)}, {t().map.nodes(marker.count)}"
					onclick={() => select(marker)}
				>
					<svg width={size(marker)} height={size(marker) * 1.12} viewBox="-2 -2 18 20" aria-hidden="true">
						<path d={hexagon(7, 8, 7.8)} />
						<text x="7" y="8" dominant-baseline="central" text-anchor="middle">{marker.count}</text>
					</svg>
				</button>
			{/each}
		</div>
	</div>
	{#if current}
		<section class="card" role="status">
			<p class="place">{nameOf(current)}</p>
			<p class="small muted numeric">
				{#each kinds as { name, nodes } (name)}<span><b>{nodes}</b> {name}</span>{/each}
			</p>
		</section>
		<ul class="card">
			{#each markers as marker (marker.key)}
				<li>
					<button type="button" class={{ chosen: marker === current }} onclick={() => select(marker)}>
						{nameOf(marker)}
						<span class="muted numeric">{t().map.nodes(marker.count)}</span>
					</button>
				</li>
			{/each}
		</ul>
	{:else if failed}
		<p class="muted">{t().map.failed}</p>
	{:else if places}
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

	.map {
		position: relative;
		margin: 0 auto;
	}

	.world {
		margin-block: 24px;
	}

	.map > svg {
		display: block;
	}

	.map > svg path {
		fill: var(--land);
	}

	.map button {
		position: absolute;
		display: flex;
		align-items: center;
		justify-content: center;
		width: 44px;
		height: 44px;
		translate: -50% -50%;
	}

	.map button path {
		fill: var(--block);
		stroke: transparent;
		stroke-width: 2;
	}

	.map [aria-pressed='true'] path {
		stroke: var(--text);
	}

	text {
		fill: #0b1020;
		font-size: 8px;
		font-weight: 700;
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
