<script lang="ts">
	import type { Snippet } from 'svelte';

	interface Props {
		title?: string;
		/** Next to the title, such as a link. */
		aside?: Snippet;
		/** Rows. Lines appear between them. */
		children: Snippet;
	}

	let { title, aside, children }: Props = $props();
</script>

<section>
	{#if title}
		<div class="head">
			<h2>{title}</h2>
			{@render aside?.()}
		</div>
	{/if}
	<div class="rows">{@render children()}</div>
</section>

<style>
	.head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		min-height: 30px;
	}

	h2 {
		color: var(--muted);
		font-size: 14px;
		font-weight: 600;
	}

	/* Rows show more if there is room for it */
	.rows {
		container-type: inline-size;
		padding: 0 14px;
		border-radius: 12px;
		background: var(--panel);
	}

	.rows > :global(* + *) {
		border-top: 1px solid var(--line);
	}
</style>
