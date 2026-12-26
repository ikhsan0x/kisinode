<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { isStake } from '#lib/explorer.svelte.ts';
	import { formatAgo, formatClock, formatDay, formatInteger, shortId } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionDetails, TransactionView } from '#lib/node/types.ts';
	import { here } from '#lib/view.ts';
	import AddressLink from '../AddressLink.svelte';
	import CopyButton from '../CopyButton.svelte';
	import Fact from '../Fact.svelte';

	let { tx, details }: { tx: TransactionView; details: TransactionDetails | undefined } = $props();
</script>

<Fact label={t().transaction.status}>
	{#if tx.failed}
		<span class="error">{t().transaction.failed}</span>
	{:else if tx.height === null}
		{t().transaction.pending}
	{:else}
		<!-- The status can be a moment behind the block that has just arrived -->
		{t().block.after(formatInteger(Math.max(0, (app.status?.height ?? 0) - tx.height)))}
	{/if}
</Fact>
{#if tx.height !== null}
	<Fact label={t().transaction.block}>
		<a href="{here('/block')}?n={tx.height}">{formatInteger(tx.height)}</a>
		{#if details?.position}
			<span class="muted">{t().transaction.position(...details.position)}</span>
		{/if}
	</Fact>
{/if}
{#if tx.time !== null}
	<Fact label={t().transaction.time}>
		{formatDay(tx.time, app.now)}, {formatClock(tx.time, true)}
		<span class="muted">({formatAgo(tx.time, app.now)})</span>
	</Fact>
{/if}
<Fact label={t().transaction.kind}>{t().transaction.kinds[tx.kind]}</Fact>
<Fact label={t().transaction.from}><AddressLink address={tx.from} copy /></Fact>
{#if tx.to}
	<Fact
		label={tx.kind === 'transfer'
			? t().transaction.to
			: isStake(tx)
				? t().stake.validator
				: t().contracts.contract}><AddressLink address={tx.to} copy /></Fact
	>
{/if}
<Fact label={t().transaction.id}><CopyButton text={tx.id} label={shortId(tx.id)} /></Fact>

<style>
	a {
		display: inline-flex;
		align-items: center;
		min-height: 42px;
	}
</style>
