<script lang="ts">
	import type { Snippet } from 'svelte';

	interface Props {
		title?: string;
		/** At the right of the title, such as a link. */
		aside?: Snippet;
		/** How it shares the row of a `.flow`, such as `3 1 460px`. */
		flex?: string;
		children: Snippet;
	}

	let { title, aside, flex, children }: Props = $props();
</script>

<section class="panel" style:flex>
	{#if title || aside}
		<div class="head">
			{#if title}<h2>{title}</h2>{/if}
			{@render aside?.()}
		</div>
	{/if}
	{@render children()}
</section>

<style>
	.head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		min-height: 24px;
		margin-bottom: 12px;
	}

	h2 {
		font-size: 16px;
		font-weight: 600;
	}
</style>
