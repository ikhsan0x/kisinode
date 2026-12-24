<script lang="ts">
	import { resolve } from '$app/paths';
	import { formatAmount, formatGwei, formatInteger, shortId } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionView } from '#lib/node/types.ts';
	import AddressLink from './AddressLink.svelte';
	import ExplorerRow from './ExplorerRow.svelte';
	import Icon from './Icon.svelte';

	/** A transaction of anybody. `TransactionRow` is for those of the user. */
	let { tx }: { tx: TransactionView } = $props();
</script>

<ExplorerRow
	title={shortId(tx.id, 4)}
	href="{resolve('/app/transaksi')}?id={tx.id}"
	time={tx.time}
	extra={[
		[tx.height === null ? '–' : formatInteger(tx.height), t().transaction.block],
		[tx.fee ? `${formatAmount(tx.fee)} KISI` : '–', t().transaction.fee],
		[tx.gasPrice ? formatGwei(tx.gasPrice) : '–', t().transaction.gasPrice]
	]}
	amount="{formatAmount(tx.value)} KISI"
	amountLabel={t().transaction.value}
>
	{#snippet icon()}<Icon name="swap" size={18} />{/snippet}
	{#snippet first()}
		<span class="muted">{t().transaction.from}</span> <AddressLink address={tx.from} />
	{/snippet}
	{#snippet second()}
		{#if tx.to}
			<span class="muted">{t().transaction.to}</span> <AddressLink address={tx.to} />
		{:else}
			{t().transaction.rotated}
		{/if}
	{/snippet}
</ExplorerRow>
