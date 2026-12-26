<script lang="ts">
	import { nameFunction } from '#lib/abi.ts';
	import { formatAmount } from '#lib/format.ts';
	import type { TransactionView } from '#lib/node/types.ts';
	import AddressLink from '../AddressLink.svelte';
	import Payment from './Payment.svelte';

	/** The calls of a batch. */
	let { tx }: { tx: TransactionView } = $props();
</script>

{#each tx.steps as step, i (i)}
	<Payment>
		<span>
			<span class="muted">{i + 1}.</span>
			<AddressLink address={step.to} />
		</span>
		<span>
			{#if step.selector}
				{#await nameFunction(step.to, step.selector) then text}{text.split('(')[0]}{/await}
			{/if}
			{#if step.value !== '0' || !step.selector}
				<b>{formatAmount(step.value, 18)} KISI</b>
			{/if}
		</span>
	</Payment>
{/each}
