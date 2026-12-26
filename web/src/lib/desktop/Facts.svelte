<script lang="ts">
	import type { Snippet } from 'svelte';

	/** `Fact`s inside of a panel, with lines between them. */
	let { children }: { children: Snippet } = $props();
</script>

<div>{@render children()}</div>

<style>
	div {
		font-size: 14px;
	}

	div > :global(* + *) {
		border-top: 1px solid var(--line);
	}

	div :global(a:not(:hover)) {
		text-decoration: none;
	}
</style>
