<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import {
		formatAgo,
		formatAmount,
		formatClock,
		formatDay,
		formatInteger
	} from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { BlockDetails } from '#lib/node/types.ts';
	import { here } from '#lib/view.ts';
	import AddressLink from '../AddressLink.svelte';
	import Fact from '../Fact.svelte';

	let { block }: { block: BlockDetails } = $props();
	const newest = $derived(app.status?.height ?? block.height);
</script>

<Fact label={t().transaction.status}>{t().block.after(formatInteger(Math.max(0, newest - block.height)))}</Fact>
<Fact label={t().block.time}>
	{formatDay(block.time, app.now)}, {formatClock(block.time, true)}
	<span class="muted">({formatAgo(block.time, app.now)})</span>
</Fact>
<Fact label={t().block.slot}>{formatInteger(block.slot)}</Fact>
<Fact label={t().block.proposer}><AddressLink address={block.proposer} copy /></Fact>
<Fact label={t().block.signers}>
	{#if block.signers.length > 0}
		{t().block.signersOf(block.signers.length, block.validators)}
	{:else}
		<a href="{here('/block')}?n={block.provenBy}">
			{t().block.provenBy(formatInteger(block.provenBy))}
		</a>
	{/if}
</Fact>
<Fact label={t().block.count}>{formatInteger(block.transactions.length)}</Fact>
<Fact label={t().block.value}>{formatAmount(block.value)} KISI</Fact>
