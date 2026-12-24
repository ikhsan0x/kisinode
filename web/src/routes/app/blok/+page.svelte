<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import {
		formatAmount,
		formatClock,
		formatDay,
		formatDecimal,
		formatInteger,
		nameOf,
		shortAddress,
		shortId
	} from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { BlockDetails } from '#lib/node/types.ts';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Page from '#lib/ui/Page.svelte';

	const height = $derived(Number(page.url.searchParams.get('n')) || 0);
	const newest = $derived(app.status?.height ?? 0);
	let block = $state.raw<BlockDetails | null>();

	$effect(() => {
		app.call('block', height).then((found) => (block = found), () => (block = null));
	});

	const href = (height: number) => `${resolve('/app/blok')}?n=${height}`;
</script>

{#snippet actions()}
	{#if height > 1}
		<a class="icon-button" href={href(height - 1)} aria-label={t().block.previous}>
			<Icon name="back" size={22} />
		</a>
	{/if}
	{#if height < newest}
		<a class="icon-button" href={href(height + 1)} aria-label={t().block.next}>
			<Icon name="next" size={22} />
		</a>
	{/if}
{/snippet}

<Page title={t().block.title(formatInteger(height))} back={resolve('/app/jelajah')} {actions}>
	{#if block}
		<Group title={t().block.summary}>
			<Fact label={t().block.time}>
				{formatDay(block.time, app.now)}, {formatClock(block.time, true)}
			</Fact>
			<Fact label={t().block.proposer}>
				<CopyButton text={block.proposer} label={shortAddress(block.proposer)} />
			</Fact>
			<Fact label={t().block.size}>
				{t().block.sizeOf(
					formatDecimal(block.bytes / 1000),
					formatDecimal((app.status?.maxBlockLen ?? 0) / 1000)
				)}
			</Fact>
			<Fact label={t().block.gas}>
				{t().block.gasOf(
					formatDecimal(block.gasUsed / 1e6),
					formatDecimal((app.status?.gasLimit ?? 0) / 1e6)
				)}
			</Fact>
			<Fact label={t().block.baseFee}>{formatAmount(block.baseFee)} KISI</Fact>
		</Group>
		<Group title={t().explore.transactions(block.transactions.length)}>
			{#each block.transactions as tx (tx.id)}
				<a class="transaction" href="{resolve('/app/transaksi')}?id={tx.id}">
					<span>
						{t().transaction.between(nameOf(tx.from), tx.to ? nameOf(tx.to) : '…')}
						<span class="mono muted">{shortId(tx.id)}</span>
					</span>
					<b class="numeric">{formatAmount(tx.value)}</b>
				</a>
			{/each}
		</Group>
		<Group title={t().block.proof}>
			<Fact label={t().block.id}><CopyButton text={block.id} label={shortId(block.id)} /></Fact>
			<Fact label={t().block.previous}>
				<CopyButton text={block.parent} label={shortId(block.parent)} />
			</Fact>
			<Fact label={t().block.root}>
				<CopyButton text={block.stateRoot} label={shortId(block.stateRoot)} />
			</Fact>
		</Group>
	{:else if block === null}
		<p class="muted">{t().block.gone}</p>
	{/if}
</Page>

<style>
	.transaction {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		min-height: 54px;
		color: var(--text);
		text-decoration: none;
	}

	.mono {
		display: block;
		font-size: 13px;
	}

	b {
		font-weight: 600;
	}
</style>
