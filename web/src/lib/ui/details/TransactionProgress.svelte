<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { formatClock, formatInteger } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionView } from '#lib/node/types.ts';
	import Countdown from '../Countdown.svelte';
	import Icon from '../Icon.svelte';
	import Lattice from '../Lattice.svelte';

	/** The way of a transaction into a block. */
	let { tx, columns }: { tx: TransactionView; columns?: number } = $props();
</script>

<ol data-testid="progress" data-included={tx.height !== null}>
	<li class="done">
		<span class="dot"><Icon name="check" size={14} width={3.5} /></span>
		{t().transaction.queued}
	</li>
	<li class={{ done: tx.height !== null }}>
		<span class="dot">
			{#if tx.height !== null}<Icon name="check" size={14} width={3.5} />{/if}
		</span>
		{#if tx.height !== null && tx.time !== null}
			{t().transaction.included(formatInteger(tx.height))}
			<span class="muted numeric time">{formatClock(tx.time, true)}</span>
		{:else}
			{t().transaction.waiting}
		{/if}
	</li>
</ol>
{#if tx.height === null}<Countdown />{/if}
<Lattice slots={app.slots} rows={2} {columns} />

<style>
	li {
		position: relative;
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 24px;
		font-weight: 600;
	}

	li + li {
		margin-top: 16px;
	}

	/* Line to the step above */
	li + li::before {
		content: '';
		position: absolute;
		top: -16px;
		left: 11px;
		width: 2px;
		height: 16px;
		background: var(--block);
	}

	.dot {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 24px;
		height: 24px;
		border: 3px solid var(--mine);
		border-radius: 50%;
	}

	.done .dot {
		border: 0;
		background: var(--block);
		color: var(--ground);
	}

	.time {
		margin-left: auto;
		font-size: 14px;
		font-weight: 400;
	}
</style>
