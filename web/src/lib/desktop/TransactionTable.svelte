<script lang="ts">
	/** Transactions of anybody. `ActivityTable` is for those of the user. */
	import { app } from '#lib/app.svelte.ts';
	import { actionOf, amountOf } from '#lib/explorer.svelte.ts';
	import { formatAgo, formatInteger, shortId } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionView } from '#lib/node/types.ts';
	import AddressLink from '#lib/ui/AddressLink.svelte';
	import { here } from '#lib/view.ts';
	import * as texts from './texts/explorer.ts';
	import { pick } from './texts/index.ts';

	interface Props {
		transactions: TransactionView[];
		/** Leaves out the block and the time, because all are in the same one. */
		inBlock?: boolean;
	}

	let { transactions, inBlock = false }: Props = $props();

	const text = $derived(pick(texts));
</script>

<div class="scroller">
	<table class="table">
		<thead>
			<tr>
				<th scope="col">{text.id}</th>
				<th scope="col">{t().transaction.kind}</th>
				<th scope="col">{t().transaction.from}</th>
				<th scope="col">{t().transaction.to}</th>
				<th scope="col" class="right">{text.amount}</th>
				{#if !inBlock}
					<th scope="col" class="right">{t().transaction.block}</th>
					<th scope="col" class="right">{text.when}</th>
				{/if}
			</tr>
		</thead>
		<tbody>
			{#each transactions as tx (tx.id)}
				<tr>
					<th scope="row"><a class="mono" href="{here('/transaction')}?id={tx.id}">{shortId(tx.id)}</a></th>
					<td class="kind">
						{actionOf(tx)}
						{#if tx.failed}<span class="tag bad">{t().transaction.failed}</span>{/if}
					</td>
					<td class="who"><AddressLink address={tx.from} /></td>
					<td class="who">{#if tx.to}<AddressLink address={tx.to} />{:else}–{/if}</td>
					<td class="right amount">{amountOf(tx) ?? '–'}</td>
					{#if !inBlock}
						<td class="right">
							{#if tx.height === null}
								–
							{:else}
								<a href="{here('/block')}?n={tx.height}">{formatInteger(tx.height)}</a>
							{/if}
						</td>
						<td class="right muted">
							{tx.time === null ? t().transaction.pending : formatAgo(tx.time, app.now)}
						</td>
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

	.kind,
	.who {
		max-width: 200px;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.who :global(a) {
		color: inherit;
	}

	.amount {
		max-width: 240px;
		overflow: hidden;
		font-weight: 600;
		text-overflow: ellipsis;
	}
</style>
