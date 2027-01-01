<script lang="ts">
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as texts from '#lib/kit/texts/shared.ts';
	import Section from '../Section.svelte';

	const text = $derived(pick(texts).list);
</script>

<Section title={text.summary}>
	<ol>
		{#each [text.how1, text.how2, text.how3] as step, i (i)}<li><b>{i + 1}</b>{step}</li>{/each}
	</ol>
</Section>

<style>
	li {
		display: flex;
		gap: 12px;
		padding: 8px 0;
	}

	b {
		display: flex;
		flex: none;
		align-items: center;
		justify-content: center;
		width: 24px;
		height: 24px;
		border-radius: 50%;
		background: var(--cell);
		font-size: 13px;
	}
</style>
