<script lang="ts">
	/** What a page says while there is nothing to show. */
	import type { Snippet } from 'svelte';
	import Section from './Section.svelte';

	let { title, text, actions }: { title: string; text: string; actions?: Snippet } = $props();
</script>

<Section>
	<h2>{title}</h2>
	<p class="muted">{text}</p>
	{@render actions?.()}
</Section>

<style>
	h2 {
		font-size: 15px;
		font-weight: 600;
	}
</style>
