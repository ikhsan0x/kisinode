<script lang="ts">
	import { hexagon } from './hexagon';

	/** Same letters as in `Lattice`. */
	let { kind, size = 13 }: { kind: string; size?: number } = $props();
</script>

<svg width={size} height={size * 1.15} viewBox="0 0 14 16" aria-hidden="true">
	<path d={hexagon(7, 8, 6.7)} data-kind={kind} />
</svg>

<style>
	svg {
		flex: none;
	}

	path {
		fill: var(--cell);
		stroke-width: 1.5;
	}

	[data-kind='b'] {
		fill: var(--block);
	}

	[data-kind='m'] {
		fill: var(--mine);
	}

	[data-kind='w'] {
		fill: none;
		stroke: var(--mine);
	}
</style>
