<script lang="ts">
	import { t } from '#lib/i18n/index.svelte.ts';
	import map from '#lib/map.json';
	import { markerName, type Area, type Marker } from '#lib/places.svelte.ts';
	import { hexagon } from './hexagon';

	interface Props {
		area: Area;
		markers: Marker[];
		current: Marker | undefined;
		onselect: (marker: Marker) => void;
		/** Takes the width of its parent, and has room for names. */
		wide?: boolean;
	}

	let { area, markers, current, onselect, wide = false }: Props = $props();

	const { w, h, path } = $derived(map[area]);
	const size = (marker: Marker) => 24 + Math.min(12, Math.log2(marker.count) * 2);
</script>

<div class={['map', area, { wide }]} style:width={wide ? '100%' : `${w}px`} style:aspect-ratio="{w} / {h}">
	<svg viewBox="0 0 {w} {h}" aria-hidden="true"><path d={path} /></svg>
	{#each markers as marker (marker.key)}
		<button
			type="button"
			style:left="{(marker.x / w) * 100}%"
			style:top="{(marker.y / h) * 100}%"
			aria-pressed={marker === current}
			aria-label="{markerName(marker)}, {t().map.nodes(marker.count)}"
			onclick={() => onselect(marker)}
		>
			<svg width={size(marker)} height={size(marker) * 1.12} viewBox="-2 -2 18 20" aria-hidden="true">
				<path d={hexagon(7, 8, 7.8)} />
				<text x="7" y="8" dominant-baseline="central" text-anchor="middle">{marker.count}</text>
			</svg>
			{#if wide}<span class={{ left: marker.x > w * 0.8 }}>{marker.places[0].city}</span>{/if}
		</button>
	{/each}
</div>

<style>
	.map {
		position: relative;
		margin: 0 auto;
	}

	.world:not(.wide) {
		margin-block: 24px;
	}

	.map > svg {
		display: block;
		width: 100%;
	}

	.map > svg path {
		fill: var(--land);
	}

	button {
		position: absolute;
		display: flex;
		align-items: center;
		justify-content: center;
		width: 44px;
		height: 44px;
		translate: -50% -50%;
	}

	button path {
		fill: var(--block);
		stroke: transparent;
		stroke-width: 2;
	}

	[aria-pressed='true'] path {
		stroke: var(--text);
	}

	text {
		fill: #0b1020;
		font-size: 8px;
		font-weight: 700;
	}

	/* Only as large as the hexagon, or neighbours cover each other */
	.wide button {
		width: 28px;
		height: 32px;
	}

	.wide button:hover,
	.wide [aria-pressed='true'] {
		z-index: 1;
	}

	span {
		position: absolute;
		left: calc(100% + 4px);
		font-size: 13px;
		font-weight: 600;
		text-shadow: 0 0 3px var(--ground), 0 0 3px var(--ground), 0 0 3px var(--ground);
		white-space: nowrap;
	}

	.left {
		right: calc(100% + 4px);
		left: auto;
	}
</style>
