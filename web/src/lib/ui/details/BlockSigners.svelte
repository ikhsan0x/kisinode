<script lang="ts">
	import type { BlockDetails } from '#lib/node/types.ts';
	import AddressLink from '../AddressLink.svelte';

	let { block }: { block: BlockDetails } = $props();
</script>

{#each block.signers as signer (signer)}
	<div><AddressLink address={signer} copy /></div>
{/each}

<style>
	div {
		display: flex;
		align-items: center;
		min-height: 42px;
	}
</style>
