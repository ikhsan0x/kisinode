<script lang="ts">
	import { functionName } from '#lib/abi.ts';
	import { isUnsigned, linkOf, nameIn, tokenIn } from '#lib/activity.ts';
	import { app } from '#lib/app.svelte.ts';
	import { formatClock, formatDay, movedBy, movementOf, shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionView } from '#lib/node/types.ts';
	import Icon from './Icon.svelte';

	/** `dated` leaves out the day, because a title above already tells it. */
	let { tx, dated = false }: { tx: TransactionView; dated?: boolean } = $props();

	const moved = $derived(movedBy(tx, app.address));
	/** Anybody can copy the symbol of a token, but not its address. */
	const token = $derived(movementOf(tx, app.address).token);
	const sent = $derived(!moved.incoming);
	const when = $derived.by(() => {
		if (tx.time === null) return t().transaction.pending;
		const clock = formatClock(tx.time);
		return dated ? clock : `${formatDay(tx.time, app.now)} ${clock}`;
	});
</script>

<a href={linkOf(tx)}>
	<span class={['direction', !sent && 'in']}><Icon name={sent ? 'up' : 'down'} size={18} /></span>
	<span class="who">
		<span class="name">{nameIn(tx, app.address)}</span>
		<span class="small muted">
			{when}
			{#if tx.failed}<span class="error">· {t().transaction.failed}</span>
			{:else if tx.kind === 'create' || (tx.kind === 'call' && !tx.dispersed && !tokenIn(tx, app.address))}
				· {functionName(tx) ?? t().transaction.kinds[tx.kind]}
			{:else if isUnsigned(tx, app.address)}
				· {t().history.unsigned}
			{/if}
		</span>
	</span>
	{#if moved.text && !tx.failed}
		<span class="moved">
			<span class={['amount', 'numeric', !sent && 'in']}>{sent ? '−' : '+'}{moved.text}</span>
			{#if token}<span class="small muted">{t().history.token(shortAddress(token))}</span>{/if}
		</span>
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

	.moved {
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		max-width: 50%;
	}

	.amount {
		max-width: 100%;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-weight: 600;
	}

	.in {
		color: var(--accent);
	}
</style>
