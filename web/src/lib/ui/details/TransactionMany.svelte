<script lang="ts">
	/** Everybody who a payment to many has paid. */
	import { formatAmount, formatToken, nameOf } from '#lib/format.ts';
	import type { TransactionView } from '#lib/node/types.ts';
	import AddressLink from '../AddressLink.svelte';
	import Payment from './Payment.svelte';

	let { tx }: { tx: TransactionView } = $props();
</script>

{#each tx.dispersed?.payments ?? [] as [to, amount], i (i)}
	{const token = $derived(tx.dispersed!.token)}
	<Payment>
		<span title={nameOf(to)}>
			<span class="muted">{i + 1}.</span>
			<AddressLink address={to} />
		</span>
		<span>
			<b>
				{token ? formatToken({ ...token, units: amount }, 18) : `${formatAmount(amount, 18)} KISI`}
			</b>
		</span>
	</Payment>
{/each}
