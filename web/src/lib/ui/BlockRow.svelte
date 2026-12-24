<script lang="ts">
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, formatDecimal, formatGwei, formatInteger, formatPercent } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { BlockView } from '#lib/node/types.ts';
	import AddressLink from './AddressLink.svelte';
	import ExplorerRow from './ExplorerRow.svelte';
	import Hexagon from './Hexagon.svelte';

	let { block }: { block: BlockView } = $props();
	const share = $derived(block.bytes / (app.status?.maxBlockLen ?? block.bytes));
</script>

<ExplorerRow
	title={formatInteger(block.height)}
	href="{resolve('/app/blok')}?n={block.height}"
	time={block.time}
	extra={[
		[formatPercent(share), t().explore.full],
		[`${formatDecimal(block.bytes / 1000)} KB`, t().block.size],
		[formatGwei(block.baseFee), t().block.baseFee]
	]}
	amount="{formatAmount(block.fees)} KISI"
	amountLabel={t().block.fees}
>
	{#snippet icon()}<Hexagon kind={block.mine ? 'm' : 'b'} size={17} />{/snippet}
	{#snippet first()}
		<span class="muted">{t().explore.by}</span> <AddressLink address={block.proposer} />
	{/snippet}
	{#snippet second()}{t().explore.transactions(block.transactions)}{/snippet}
</ExplorerRow>
