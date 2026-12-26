<script lang="ts">
	import type { Snippet } from 'svelte';

	/** Two things next to each other, or below each other if they do not fit. */
	let { children }: { children: Snippet } = $props();
</script>

<div class="numeric">{@render children()}</div>

<style>
	div {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		gap: 0 12px;
		padding: 9px 0;
	}

	div :global(b) {
		font-weight: 600;
	}
</style>
