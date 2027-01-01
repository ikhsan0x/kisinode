<script lang="ts">
	/** A form, which is a panel on computers. */
	import type { Snippet } from 'svelte';
	import Panel from '#lib/desktop/Panel.svelte';
	import { isDesktop } from '#lib/view.ts';

	let { title, onsubmit, children }: { title?: string; onsubmit: () => void; children: Snippet } = $props();

	function submit(event: SubmitEvent) {
		event.preventDefault();
		onsubmit();
	}
</script>

{#snippet form()}
	<form class="stack" novalidate onsubmit={submit}>{@render children()}</form>
{/snippet}

{#if isDesktop()}
	<Panel {title}>{@render form()}</Panel>
{:else}
	{@render form()}
{/if}
