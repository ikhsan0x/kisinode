<script lang="ts">
	import { functionName } from '#lib/abi.ts';
	import { titleOf } from '#lib/activity.ts';
	import { app } from '#lib/app.svelte.ts';
	import { headingOf, isStake } from '#lib/explorer.svelte.ts';
	import { formatAmount, nameOf } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionView } from '#lib/node/types.ts';

	let { tx }: { tx: TransactionView } = $props();

	const sent = $derived(tx.from === app.address);
	const received = $derived(tx.to === app.address);
	/** What a stake has moved, in any direction. */
	const staked = $derived(tx.returned ?? (tx.value !== '0' ? tx.value : null));
</script>

<section>
	<p class="muted">{headingOf(tx)}</p>
	{#if isStake(tx)}
		<p class="amount">{t().transaction.kinds[tx.kind]}</p>
		{#if staked}<p class="numeric"><b>{formatAmount(staked, 18)} KISI</b></p>{/if}
	{:else if tx.kind === 'transfer' || tx.value !== '0'}
		<p class="amount numeric">
			{sent && !received ? '−' : received && !sent ? '+' : ''}{formatAmount(tx.value, 18)} KISI
		</p>
	{:else}
		<p class="amount">
			{(tx.dispersed ? titleOf(tx) : functionName(tx)) ??
				(tx.kind === 'create' && tx.to ? nameOf(tx.to) : t().transaction.kinds[tx.kind])}
		</p>
	{/if}
</section>

<style>
	.amount {
		overflow-wrap: anywhere;
		font-size: 32px;
		font-weight: 700;
		line-height: 1.2;
	}

	b {
		font-weight: 600;
	}
</style>
