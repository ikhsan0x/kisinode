<script lang="ts">
	import { formatToken, isNobody } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionView } from '#lib/node/types.ts';
	import AddressLink from '../AddressLink.svelte';
	import Payment from './Payment.svelte';

	let { tx }: { tx: TransactionView } = $props();
</script>

{#each tx.tokens as payment, i (i)}
	<Payment>
		<b>{formatToken(payment, 8)}</b>
		<span class="small muted">{t().history.token('')}<AddressLink address={payment.address} /></span>
		<span class="muted">
			{#if isNobody(payment.from)}
				{t().transaction.minted} <AddressLink address={payment.to} />
			{:else}
				<AddressLink address={payment.from} /> → <AddressLink address={payment.to} />
			{/if}
		</span>
	</Payment>
{/each}
{#if tx.moreTokens}<p class="small muted">{t().transaction.moreTokens}</p>{/if}
