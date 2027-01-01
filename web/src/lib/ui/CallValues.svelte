<script lang="ts">
	import { readInput, type AbiFunction } from '#lib/abi.ts';
	import { t } from '#lib/i18n/index.svelte.ts';

	/** The values of a call as contracts will read them, once more before somebody signs it.
	 * What was typed, or came with a link, can have parts that are not in the call. */
	let { item, input }: { item: AbiFunction; input: string } = $props();
</script>

<ul class="card">
	{#await readInput(item, input.replace(/^0x/, ''))}
		<li class="muted">{t().common.loading}</li>
	{:then values}
		{#each values ?? [] as { name, text }, i (i)}
			<li class="output"><span class="muted">{name}</span> {text}</li>
		{:else}
			<li class="muted">{t().contracts.noArguments}</li>
		{/each}
	{/await}
</ul>

<style>
	.output {
		overflow-wrap: anywhere;
	}
</style>
