<script lang="ts">
	import { formatAmount } from '#lib/format.ts';
	import type { TransactionView } from '#lib/node/types.ts';
	import AddressLink from '../AddressLink.svelte';
	import Payment from './Payment.svelte';

	/** The validators of a stake. */
	let { tx }: { tx: TransactionView } = $props();
</script>

{#each tx.targets as [validator, amount] (validator)}
	<Payment>
		<AddressLink address={validator} />
		<b>{formatAmount(amount)} KISI</b>
	</Payment>
{/each}
