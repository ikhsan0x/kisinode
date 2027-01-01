<script lang="ts">
	import { linkOf } from '#lib/activity.ts';
	import { app } from '#lib/app.svelte.ts';
	import { formatAgo, formatClock, formatCost, formatDay } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionView } from '#lib/node/types.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import { here } from '#lib/view.ts';
	import { describe, paidFee } from './activity.ts';
	import { pick } from './texts/index.ts';
	import * as texts from './texts/wallet.ts';

	interface Props {
		transactions: TransactionView[];
		/** With the exact time and the fee. */
		full?: boolean;
	}

	let { transactions, full = false }: Props = $props();

	const text = $derived(pick(texts).table);
	const exact = (time: number) => `${formatDay(time, app.now)}, ${formatClock(time)}`;
</script>

<div class="scroller">
	<table class="table">
		<thead>
			<tr>
				<th scope="col">{text.what}</th>
				<th scope="col">{text.with}</th>
				<th scope="col">{text.when}</th>
				<th scope="col" class="right">{text.amount}</th>
				{#if full}<th scope="col" class="right">{text.fee} (KISI)</th>{/if}
			</tr>
		</thead>
		<tbody>
			{#each transactions as tx (tx.id)}
				{const { icon, what, who, party, amount, token } = $derived(describe(tx, app.address))}
				{const fee = $derived(paidFee(tx, app.address))}
				<tr>
					<th scope="row">
						<a class="what" href={linkOf(tx)}>
							<span class="muted"><Icon name={icon} size={18} width={1.8} /></span>
							<span>{what}</span>
							{#if tx.failed}<span class="tag bad">{t().transaction.failed}</span>{/if}
						</a>
					</th>
					<td class="muted who">
						{#if party}<a href="{here('/address')}?a={party}">{who}</a>{:else}{who || '–'}{/if}
					</td>
					<td class="muted time">
						{#if tx.time === null}
							<span class="tag">{t().transaction.pending}</span>
						{:else if full}
							{exact(tx.time)}
						{:else}
							<span title={exact(tx.time)}>{formatAgo(tx.time, app.now)}</span>
						{/if}
					</td>
					<td class="right"><b>{amount || '–'}</b>{#if token}<br /><span class="small muted time">{t().history.token(token)}</span>{/if}</td>
					{#if full}<td class="right muted time">{fee ? formatCost(fee) : '–'}</td>{/if}
				</tr>
			{/each}
		</tbody>
	</table>
</div>

<style>
	.what {
		display: flex;
		align-items: center;
		gap: 10px;
		color: var(--text);
	}

	.what > .muted {
		display: flex;
	}

	.who a {
		color: inherit;
	}

	.time {
		white-space: nowrap;
	}

	b {
		font-weight: 600;
		white-space: nowrap;
	}
</style>
