<script lang="ts">
	import { actionOf, amountOf } from '#lib/explorer.svelte.ts';
	import { shortId } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionView } from '#lib/node/types.ts';
	import { here } from '#lib/view.ts';
	import AddressLink from './AddressLink.svelte';
	import ExplorerRow from './ExplorerRow.svelte';

	/** A transaction of anybody. `TransactionRow` is for those of the user. */
	let { tx }: { tx: TransactionView } = $props();

	const amount = $derived(tx.failed ? t().transaction.failed : (amountOf(tx) ?? actionOf(tx)));
</script>

<ExplorerRow
	title={shortId(tx.id, 4)}
	href="{here('/transaction')}?id={tx.id}"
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
