<script lang="ts">
	import { t } from '#lib/i18n/index.svelte.ts';
	import { hexagon } from './hexagon';

	const COLUMNS = 13;
	const WIDTH = 330;
	const CELL = WIDTH / (COLUMNS + 0.5);
	const RADIUS = CELL / Math.sqrt(3);

	/** One letter per slot, oldest first. See `WebNode::slots` in wasm/src/node.rs. */
	let { slots, rows }: { slots: string; rows: number } = $props();

	const shown = $derived(slots.slice(-rows * COLUMNS).padStart(rows * COLUMNS, '-'));
	const height = $derived(2 * RADIUS + 1.5 * RADIUS * (rows - 1));
	const cells = $derived(
		[...shown].map((kind, i) => {
			const row = Math.floor(i / COLUMNS);
			// Every other row is shifted by half a cell
			const x = CELL * ((i % COLUMNS) + 0.5 + (row % 2) / 2);
			const now = i === shown.length - 1 && kind === '-';
			const path = hexagon(x, RADIUS + 1.5 * RADIUS * row, RADIUS - (now || kind === '?' ? 2.4 : 1.7));
			return { path, kind: now ? 'now' : kind };
		})
	);
</script>

<svg viewBox="0 0 {WIDTH} {height}" role="img" aria-label={t().home.lattice}>
	{#each cells as { path, kind }, i (i)}
		<path d={path} data-kind={kind} />
	{/each}
</svg>

<style>
	svg {
		display: block;
		width: 100%;
	}

	path {
		fill: var(--cell);
		stroke-width: 1.4;
		transition: fill 0.3s;
	}

	[data-kind='b'] {
		fill: var(--block);
	}

	[data-kind='m'] {
		fill: var(--mine);
	}

	[data-kind='now'] {
		fill: none;
		stroke: var(--text);
	}

	[data-kind='?'] {
		fill: none;
		stroke: var(--line);
	}

	@media (prefers-reduced-motion: reduce) {
		path {
			transition: none;
		}
	}
</style>
