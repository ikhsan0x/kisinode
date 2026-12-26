<script lang="ts">
	import type { AbiFunction } from '#lib/abi.ts';
	import { t } from '#lib/i18n/index.svelte.ts';

	/** What somebody has typed for a call, once more before they sign it. */
	let { item, texts }: { item: AbiFunction; texts: string[] } = $props();
</script>

<ul class="card">
	{#each item.inputs as param, i (i)}
		<li class="output"><span class="muted">{param.name || param.type}</span> {texts[i]}</li>
	{:else}
		<li class="muted">{t().contracts.noArguments}</li>
	{/each}
</ul>

<style>
	.output {
		overflow-wrap: anywhere;
	}
</style>
