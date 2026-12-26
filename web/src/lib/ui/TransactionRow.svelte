<script lang="ts">
	import { functionName } from '#lib/abi.ts';
	import { nameIn, tokenIn } from '#lib/activity.ts';
	import { app } from '#lib/app.svelte.ts';
	import { formatClock, formatDay, movedBy } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionView } from '#lib/node/types.ts';
	import { here } from '#lib/view.ts';
	import Icon from './Icon.svelte';

	/** `dated` leaves out the day, because a title above already tells it. */
	let { tx, dated = false }: { tx: TransactionView; dated?: boolean } = $props();

	const moved = $derived(movedBy(tx, app.address));
	const sent = $derived(!moved.incoming);
	const when = $derived.by(() => {
		if (tx.time === null) return t().transaction.pending;
		const clock = formatClock(tx.time);
		return dated ? clock : `${formatDay(tx.time, app.now)} ${clock}`;
	});
</script>

<a href="{here('/transaction')}?id={tx.id}">
	<span class={['direction', !sent && 'in']}><Icon name={sent ? 'up' : 'down'} size={18} /></span>
	<span class="who">
		<span class="name">{nameIn(tx, app.address)}</span>
		<span class="small muted">
			{when}
			{#if tx.failed}<span class="error">· {t().transaction.failed}</span>
			{:else if tx.kind === 'create' || (tx.kind === 'call' && !tokenIn(tx, app.address))}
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
