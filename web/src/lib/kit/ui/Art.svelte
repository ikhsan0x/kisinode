<script lang="ts">
	/** The picture of a unique token, drawn from where it comes from and its number. A link
	 * of a token is never loaded, because its website would see the visitor. */
	import { hexagon } from '#lib/ui/hexagon.ts';

	let { seed, size }: { seed: string; size?: number } = $props();

	/** A number between 0 and 1 for each cell, always the same for the same seed. */
	const cells = $derived.by(() => {
		let state = [...seed].reduce((hash, char) => Math.imul(hash ^ char.charCodeAt(0), 16_777_619), 2_166_136_261);
		return Array.from({ length: 25 }, (_, i) => {
			state = (Math.imul(state, 1_103_515_245) + 12_345) | 0;
			const value = (state >>> 16) / 65_536;
			const [x, y] = [i % 5, Math.floor(i / 5)];
			return {
				path: hexagon(12 + x * 19 + (y % 2) * 9.5, 14 + y * 18, 9),
				color: value < 0.34 ? 'var(--block)' : value < 0.58 ? 'var(--mine)' : 'var(--line)'
			};
		});
	});
</script>

<svg viewBox="0 -5 110 110" preserveAspectRatio="xMidYMid slice" width={size} height={size} aria-hidden="true">
	{#each cells as { path, color }, i (i)}<path d={path} fill={color} />{/each}
</svg>

<style>
	svg {
		display: block;
		flex: none;
		border-radius: 12px;
		background: var(--cell);
	}
</style>
