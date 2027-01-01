<script lang="ts">
	/** Between the own unique tokens and the own collections. Computers have tabs for it. */
	import { goto } from '$app/navigation';
	import { pick } from '#lib/desktop/texts/index.ts';
	import Choice from '#lib/ui/Choice.svelte';
	import { here, isDesktop } from '#lib/view.ts';
	import * as unique from '../texts/unique.ts';

	let { value }: { value: 'yours' | 'made' } = $props();

	const text = $derived(pick(unique).unique);
</script>

{#if !isDesktop()}
	<Choice
		label={text.title}
		{value}
		onchange={(chosen) =>
			goto(here(chosen === 'yours' ? '/tokens/unique' : '/tokens/collections'), { replaceState: true })}
		options={[
			{ value: 'yours', label: text.yours },
			{ value: 'made', label: text.madeShort }
		]}
	/>
{/if}
