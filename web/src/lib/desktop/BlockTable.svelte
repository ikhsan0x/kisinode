<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { formatAgo, formatDecimal, formatInteger, formatPercent } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { BlockView } from '#lib/node/types.ts';
	import AddressLink from '#lib/ui/AddressLink.svelte';
	import Meter from '#lib/ui/Meter.svelte';
	import { here } from '#lib/view.ts';
	import SortHead from './SortHead.svelte';
	import * as texts from './texts/explorer.ts';
	import { pick } from './texts/index.ts';

	interface Props {
		/** The newest first. */
		blocks: BlockView[];
		/** With everything about a block, and sorted as the user wants. */
		full?: boolean;
	}

	let { blocks, full = false }: Props = $props();

	type Column = 'height' | 'transactions' | 'gasUsed';
	let column = $state<Column>('height');
	let ascending = $state(false);

	const text = $derived(pick(texts));
	const status = $derived(app.status);
	const sorted = $derived.by(() => {
		const sorted = blocks.toSorted((a, b) => b[column] - a[column] || b.height - a.height);
		return ascending ? sorted.reverse() : sorted;
	});
	const slotOf = ({ time }: BlockView) =>
		status ? Math.round((time - status.startTime) / status.slotSeconds) : 0;

	function sort(by: Column) {
		ascending = by === column && !ascending;
		column = by;
	}
</script>

{#snippet head(by: Column, label: string, right = false)}
	{#if full}
		{const order = $derived(ascending ? ('ascending' as const) : ('descending' as const))}
		<SortHead {label} {right} order={by === column ? order : undefined} onclick={() => sort(by)} />
	{:else}
		<th scope="col" class={{ right }}>{label}</th>
	{/if}
{/snippet}

<div class="scroller">
	<table class="table">
		<thead>
			<tr>
				{@render head('height', t().transaction.block)}
				<th scope="col">{text.made}</th>
				{#if full}<th scope="col" class="right">{text.slot}</th>{/if}
				{@render head('transactions', text.transactions, true)}
				<th scope="col">{text.builtBy}</th>
				{#if full}
					{@render head('gasUsed', text.gasUsed, true)}
					<th scope="col" class="right">{text.size}</th>
				{:else}
					<th scope="col" class="right">{text.full}</th>
				{/if}
			</tr>
		</thead>
		<tbody>
			{#each sorted as block (block.height)}
				<tr>
					<th scope="row">
						<a href="{here('/block')}?n={block.height}">{formatInteger(block.height)}</a>
					</th>
					<td class="muted">{formatAgo(block.time, app.now)}</td>
					{#if full}<td class="right">{formatInteger(slotOf(block))}</td>{/if}
					<td class="right">{formatInteger(block.transactions)}</td>
					<td class="who"><AddressLink address={block.proposer} /></td>
					{#if full}
						<td class="right">
							<span class="gas">
								{formatInteger(block.gasUsed)}
								<span class="meter"><Meter share={block.gasUsed / (status?.gasLimit ?? Infinity)} /></span>
							</span>
						</td>
						<td class="right">{formatDecimal(block.bytes / 1000)} KB</td>
					{:else}
						<td class="right">{formatPercent(block.bytes / (status?.maxBlockLen ?? Infinity))}</td>
					{/if}
				</tr>
			{/each}
		</tbody>
	</table>
</div>

<style>
	td {
		white-space: nowrap;
	}

	.who :global(a) {
		color: inherit;
	}

	.gas {
		display: flex;
		align-items: center;
		justify-content: flex-end;
		gap: 10px;
	}

	.meter {
		width: 70px;
	}
</style>
