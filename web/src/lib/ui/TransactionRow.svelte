<script lang="ts">
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, formatClock, formatDay, nameOf } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionView } from '#lib/node/types.ts';
	import Icon from './Icon.svelte';

	/** `dated` leaves out the day, because a title above already tells it. */
	let { tx, dated = false }: { tx: TransactionView; dated?: boolean } = $props();

	const sent = $derived(tx.from === app.address);
	const name = $derived(
		tx.kind === 'transfer' ? nameOf((sent ? tx.to : tx.from) ?? tx.from) : t().transaction.rotated
	);
	const when = $derived.by(() => {
		if (tx.time === null) return t().transaction.pending;
		const clock = formatClock(tx.time);
		return dated ? clock : `${formatDay(tx.time, app.now)} ${clock}`;
	});
</script>

<a href="{resolve('/app/transaksi')}?id={tx.id}">
	<span class={['direction', !sent && 'in']}><Icon name={sent ? 'up' : 'down'} size={18} /></span>
	<span class="who">
		<span class="name">{name}</span>
		<span class="small muted">{when}</span>
	</span>
	<span class={['amount', 'numeric', !sent && 'in']}>
		{sent ? '−' : '+'}{formatAmount(tx.value)}
	</span>
</a>

<style>
	a {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 52px;
		color: var(--text);
		text-decoration: none;
	}

	.direction {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 32px;
		height: 32px;
		border-radius: 9px;
		background: var(--cell);
	}

	.who {
		flex: 1;
		min-width: 0;
	}

	.who span {
		display: block;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.name {
		font-weight: 500;
	}

	.amount {
		font-weight: 600;
	}

	.in {
		color: var(--accent);
	}
</style>
