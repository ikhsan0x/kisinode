<script lang="ts">
	/** The main part and what belongs next to it. On phones, that comes below. */
	import type { Snippet } from 'svelte';
	import { isDesktop } from '#lib/view.ts';

	let { children, side }: { children: Snippet; side?: Snippet } = $props();
</script>

{#if isDesktop()}
	<div class="flow">
		<div class="stacked" style:flex="3 1 460px">{@render children()}</div>
		{#if side}<div class="stacked" style:flex="2 1 300px">{@render side()}</div>{/if}
	</div>
{:else}
	{@render children()}
	{@render side?.()}
{/if}
