<script lang="ts">
	/** A part of a page: a panel on computers. On phones, a title above its content. */
	import type { Snippet } from 'svelte';
	import Panel from '#lib/desktop/Panel.svelte';
	import { isDesktop } from '#lib/view.ts';

	interface Props {
		title?: string;
		/** At the right of the title. */
		aside?: Snippet;
		/** Only rows, which bring the space around them. Everything else gets a card. */
		rows?: boolean;
		children: Snippet;
	}

	let { title, aside, rows = false, children }: Props = $props();
</script>

{#if isDesktop()}
	<Panel {title} {aside}><div class={rows ? 'rows' : 'stack'}>{@render children()}</div></Panel>
{:else}
	<section>
		{#if title}
			<div class="head">
				<h2>{title}</h2>
				{@render aside?.()}
			</div>
		{/if}
		<div class={rows ? 'rows padded' : 'card stack'}>{@render children()}</div>
	</section>
{/if}

<style>
	.head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		min-height: 30px;
	}

	h2 {
		color: var(--muted);
		font-size: 14px;
		font-weight: 600;
	}

	.padded {
		padding: 0 14px;
		border-radius: 12px;
		background: var(--panel);
		box-shadow: inset 0 0 0 1px var(--rim);
	}

	.rows > :global(* + *) {
		border-top: 1px solid var(--line);
	}
</style>
