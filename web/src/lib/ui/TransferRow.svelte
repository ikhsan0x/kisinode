<script lang="ts">
	import { resolve } from '$app/paths';
	import { functionName } from '#lib/abi.ts';
	import { formatAmount, formatToken, shortId } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionView } from '#lib/node/types.ts';
	import AddressLink from './AddressLink.svelte';
	import ExplorerRow from './ExplorerRow.svelte';

	/** A transaction of anybody. `TransactionRow` is for those of the user. */
	let { tx }: { tx: TransactionView } = $props();

	const amount = $derived.by(() => {
		if (tx.failed) return t().transaction.failed;
		if (tx.returned) return `${formatAmount(tx.returned)} KISI`;
		if (tx.kind === 'transfer' || tx.value !== '0') return `${formatAmount(tx.value)} KISI`;
		// A new token belongs to its creator, which is not a payment
		if (tx.kind === 'call' && tx.tokens.length > 0) return formatToken(tx.tokens[0]);
		return functionName(tx) ?? t().transaction.kinds[tx.kind];
	});
</script>

<ExplorerRow
	title={shortId(tx.id, 4)}
	href="{resolve('/app/transaction')}?id={tx.id}"
	time={tx.time}
	{amount}
>
	{#snippet first()}
		<span class="muted">{t().transaction.from}</span> <AddressLink address={tx.from} />
	{/snippet}
	{#snippet second()}
		{#if tx.to}
			<span class="muted">{t().transaction.to}</span> <AddressLink address={tx.to} />
		{:else}
			{t().transaction.kinds[tx.kind]}
		{/if}
	{/snippet}
</ExplorerRow>
