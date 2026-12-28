<script lang="ts">
	import { formatCost, formatGwei, formatInteger, tipOf } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionDetails, TransactionView } from '#lib/node/types.ts';
	import AddressLink from '../AddressLink.svelte';
	import Fact from '../Fact.svelte';
	import GasParts from '../GasParts.svelte';

	let { tx, details }: { tx: TransactionView; details: TransactionDetails | undefined } = $props();
	const tip = $derived(details?.baseFee && tx.gasPrice ? tipOf(tx.gasPrice, details.baseFee) : null);
</script>

{#if tx.fee}<Fact label={t().send.fee}>{formatCost(tx.fee)} KISI</Fact>{/if}
{#if tx.sponsor}
	<Fact label={t().transaction.sponsor}><AddressLink address={tx.sponsor} /></Fact>
{/if}
{#if details}
	<Fact label={t().transaction.gas}>
		{t().transaction.gasOf(formatInteger(details.gasUsed), formatInteger(details.gasLimit))}
	</Fact>
	<GasParts {details} />
{/if}
{#if tx.gasPrice}
	<Fact label={t().transaction.gasPrice}>{formatGwei(tx.gasPrice)}</Fact>
{/if}
{#if details}
	{#if details.baseFee && tip !== null}
		<Fact label={t().block.baseFee}>{formatGwei(details.baseFee)}</Fact>
		<Fact label={t().transaction.tip}>{formatGwei(tip)}</Fact>
	{/if}
	<Fact label={t().transaction.maxFee}>{formatGwei(details.maxFee)}</Fact>
{/if}
