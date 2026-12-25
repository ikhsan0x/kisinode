<script lang="ts">
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import { formatInteger, formatPercent } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { BlockView } from '#lib/node/types.ts';
	import AddressLink from './AddressLink.svelte';
	import ExplorerRow from './ExplorerRow.svelte';

	let { block }: { block: BlockView } = $props();
	const share = $derived(block.bytes / (app.status?.maxBlockLen ?? block.bytes));
</script>

<ExplorerRow
	title={formatInteger(block.height)}
	href="{resolve('/app/block')}?n={block.height}"
	time={block.time}
	amount={t().explore.full(formatPercent(share))}
>
	{#snippet first()}
		<span class="muted">{t().explore.by}</span> <AddressLink address={block.proposer} />
	{/snippet}
	{#snippet second()}{t().explore.transactions(block.transactions)}{/snippet}
</ExplorerRow>
