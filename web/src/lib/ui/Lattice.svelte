<script lang="ts">
	import { t } from '#lib/i18n/index.svelte.ts';
	import { here } from '#lib/view.ts';
	import { hexagon } from './hexagon';

	const CELL = 330 / 13.5;
	const RADIUS = CELL / Math.sqrt(3);

	interface Props {
		/** One letter per slot, oldest first. See `WebNode::slots` in wasm/src/node.rs. */
		slots: string;
		rows: number;
		columns?: number;
		/** Height of the newest block. With it, every block leads to its page. */
		newest?: number;
		/** Gets the height of the block under the pointer. */
		onpoint?: (height?: number) => void;
	}

	let { slots, rows, columns = 13, newest, onpoint }: Props = $props();

	const shown = $derived(slots.slice(-rows * columns).padStart(rows * columns, '-'));
	const width = $derived(CELL * (columns + 0.5));
	const height = $derived(2 * RADIUS + 1.5 * RADIUS * (rows - 1));
	const isBlock = (kind: string) => kind === 'b' || kind === 'm';
	const cells = $derived(
		[...shown].map((kind, i) => {
			const row = Math.floor(i / columns);
			// Every other row is shifted by half a cell
			const x = CELL * ((i % columns) + 0.5 + (row % 2) / 2);
			const now = i === shown.length - 1 && kind === '-';
			const path = hexagon(x, RADIUS + 1.5 * RADIUS * row, RADIUS - (now || kind === '?' ? 2.4 : 1.7));
			return { path, kind: now ? 'now' : kind };
		})
	);
	/** Heights have no gaps, so counting back from the newest block finds all of them. */
	const heights = $derived.by(() => {
		let next = newest ?? 0;
		const heights = [...shown].reverse().map((kind) => (isBlock(kind) ? next-- : 0));
		return newest === undefined ? [] : heights.reverse();
	});
</script>

<svg viewBox="0 0 {width} {height}" role="img" aria-label={t().home.lattice}>
	{#each cells as { path, kind }, i (i)}
		{#if heights[i] > 0}
			<!-- For the pointer only. The keyboard has the same links in a table -->
			<a
				href="{here('/block')}?n={heights[i]}"
				tabindex="-1"
				aria-hidden="true"
				onpointerenter={() => onpoint?.(heights[i])}
				onpointerleave={() => onpoint?.()}><path d={path} data-kind={kind} /></a
			>
		{:else}
			<path d={path} data-kind={kind} />
		{/if}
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

	a:hover path {
		stroke: var(--text);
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
