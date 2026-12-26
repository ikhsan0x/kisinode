<script lang="ts">
	import { formatInteger, shortId } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { BlockDetails } from '#lib/node/types.ts';
	import { here } from '#lib/view.ts';
	import CopyButton from '../CopyButton.svelte';
	import Fact from '../Fact.svelte';

	let { block }: { block: BlockDetails } = $props();
</script>

{#snippet copy(id: string)}<CopyButton text={id} label={shortId(id)} />{/snippet}

<Fact label={t().block.id}>{@render copy(block.id)}</Fact>
<Fact label={t().block.previous}>
	{#if block.height > 1}
		<a href="{here('/block')}?n={block.height - 1}" data-sveltekit-replacestate>
			{formatInteger(block.height - 1)}
		</a>
	{/if}
	{@render copy(block.parent)}
</Fact>
<Fact label={t().block.root}>{@render copy(block.stateRoot)}</Fact>
<Fact label={t().block.transactionsRoot}>{@render copy(block.transactionsRoot)}</Fact>
<Fact label={t().block.witnessRoot}>{@render copy(block.witnessRoot)}</Fact>
<Fact label={t().block.validatorsRoot}>{@render copy(block.validatorsRoot)}</Fact>
<Fact label={t().block.version}>{block.version}</Fact>
<Fact label={t().block.signedWith}>ML-DSA-44</Fact>

<style>
	a {
		display: inline-flex;
		align-items: center;
		min-height: 42px;
		margin-right: 8px;
	}
</style>
