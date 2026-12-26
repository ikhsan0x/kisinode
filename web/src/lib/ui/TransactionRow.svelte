<script lang="ts">
	import { resolve } from '$app/paths';
	import { functionName } from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import { formatClock, formatDay, movedBy, nameOf } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionView } from '#lib/node/types.ts';
	import Icon from './Icon.svelte';

	/** `dated` leaves out the day, because a title above already tells it. */
	let { tx, dated = false }: { tx: TransactionView; dated?: boolean } = $props();

	const moved = $derived(movedBy(tx, app.address));
	const sent = $derived(!moved.incoming);
	/** Whom a token went to or came from is more interesting than its contract. */
	const token = $derived(
		tx.tokens.find(({ from, to }) => (sent ? from : to) === app.address && from !== to)
	);
	const name = $derived.by(() => {
		if (!sent && tx.steps.length > 0) return nameOf(tx.from);
		if (!['transfer', 'call', 'create'].includes(tx.kind)) return t().transaction.kinds[tx.kind];
		if (tx.kind === 'create') return tx.to ? nameOf(tx.to) : t().transaction.kinds.create;
		if (token) return nameOf(sent ? token.to : token.from);
		return nameOf((sent ? tx.to : tx.from) ?? tx.from);
	});
	const when = $derived.by(() => {
		if (tx.time === null) return t().transaction.pending;
		const clock = formatClock(tx.time);
		return dated ? clock : `${formatDay(tx.time, app.now)} ${clock}`;
	});
</script>

<a href="{resolve('/app/transaction')}?id={tx.id}">
	<span class={['direction', !sent && 'in']}><Icon name={sent ? 'up' : 'down'} size={18} /></span>
	<span class="who">
		<span class="name">{name}</span>
		<span class="small muted">
			{when}
			{#if tx.failed}<span class="error">· {t().transaction.failed}</span>
			{:else if tx.kind === 'create' || (tx.kind === 'call' && !token)}
				· {functionName(tx) ?? t().transaction.kinds[tx.kind]}
			{/if}
		</span>
	</span>
	{#if moved.text && !tx.failed}
		<span class={['amount', 'numeric', !sent && 'in']}>{sent ? '−' : '+'}{moved.text}</span>
	{/if}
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

	.who > span {
		display: block;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.name {
		font-weight: 500;
	}

	.amount {
		max-width: 50%;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-weight: 600;
	}

	.in {
		color: var(--accent);
	}
</style>
