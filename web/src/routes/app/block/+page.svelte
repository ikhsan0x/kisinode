<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import {
		formatAgo,
		formatAmount,
		formatClock,
		formatDay,
		formatDecimal,
		formatGwei,
		formatInteger,
		formatPercent,
		shortId
	} from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { BlockDetails } from '#lib/node/types.ts';
	import AddressLink from '#lib/ui/AddressLink.svelte';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import ExplorerLink from '#lib/ui/ExplorerLink.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Meter from '#lib/ui/Meter.svelte';
	import Page from '#lib/ui/Page.svelte';
	import TransferRow from '#lib/ui/TransferRow.svelte';

	const PAGE = 10;

	const height = $derived(Number(page.url.searchParams.get('n')) || 0);
	const status = $derived(app.status);
	const newest = $derived(status?.height ?? 0);
	let block = $state.raw<BlockDetails | null>();
	let limit = $state(PAGE);

	$effect(() => {
		limit = PAGE;
		app.call('block', height).then((found) => (block = found), () => (block = null));
	});

	const href = (height: number) => `${resolve('/app/block')}?n=${height}`;
</script>

{#snippet actions()}
	{#if height > 1}
		<a
			class="icon-button"
			href={href(height - 1)}
			aria-label={t().block.previous}
			data-sveltekit-replacestate
		>
			<Icon name="back" size={22} />
		</a>
	{/if}
	{#if height < newest}
		<a
			class="icon-button"
			href={href(height + 1)}
			aria-label={t().block.next}
			data-sveltekit-replacestate
		>
			<Icon name="next" size={22} />
		</a>
	{/if}
{/snippet}

{#snippet copy(id: string)}<CopyButton text={id} label={shortId(id)} />{/snippet}

<Page
	title={t().block.title(formatInteger(height))}
	back={resolve('/app/explore')}
	tab="explore"
	{actions}
>
	{#if block && status}
		<Group title={t().block.summary}>
			<Fact label={t().transaction.status}>{t().block.after(formatInteger(newest - height))}</Fact>
			<Fact label={t().block.time}>
				{formatDay(block.time, app.now)}, {formatClock(block.time, true)}
				<span class="muted">({formatAgo(block.time, app.now)})</span>
			</Fact>
			<Fact label={t().block.slot}>{formatInteger(block.slot)}</Fact>
			<Fact label={t().block.proposer}><AddressLink address={block.proposer} copy /></Fact>
			<Fact label={t().block.signers}>
				{#if block.signers.length > 0}
					{t().block.signersOf(block.signers.length, block.validators)}
				{:else}
					<a href={href(block.provenBy)}>{t().block.provenBy(formatInteger(block.provenBy))}</a>
				{/if}
			</Fact>
			<Fact label={t().block.count}>{formatInteger(block.transactions.length)}</Fact>
			<Fact label={t().block.value}>{formatAmount(block.value)} KISI</Fact>
		</Group>
		<Group title={t().block.capacity}>
			<div class="limit">
				<Fact label={t().block.size}>
					{t().block.sizeOf(
						formatDecimal(block.bytes / 1000),
						formatDecimal(status.maxBlockLen / 1000)
					)}
					<span class="muted">({formatPercent(block.bytes / status.maxBlockLen)})</span>
				</Fact>
				<Meter share={block.bytes / status.maxBlockLen} />
			</div>
			<div class="limit">
				<Fact label={t().block.gas}>
					{t().block.gasOf(
						formatDecimal(block.gasUsed / 1e6),
						formatDecimal(status.gasLimit / 1e6)
					)}
					<span class="muted">({formatPercent(block.gasUsed / status.gasLimit)})</span>
				</Fact>
				<Meter share={block.gasUsed / status.gasLimit} />
			</div>
		</Group>
		<Group title={t().transaction.fee}>
			<Fact label={t().block.baseFee}>{formatGwei(block.baseFee)}</Fact>
			<Fact label={t().block.fees}>{formatAmount(block.fees)} KISI</Fact>
			<Fact label={t().block.toProposer(100 - status.communityPercent)}>
				{formatAmount(block.proposerFees)} KISI
			</Fact>
			<Fact label={t().block.toCommunity(status.communityPercent)}>
				{formatAmount(block.communityFees)} KISI
			</Fact>
		</Group>
		<Group title={t().explore.transactions(block.transactions.length)}>
			{#each block.transactions.slice(0, limit) as tx (tx.id)}
				<TransferRow {tx} />
			{/each}
		</Group>
		{#if block.transactions.length > limit}
			<button class="button quiet" type="button" onclick={() => (limit = Infinity)}>
				{t().explore.more}
			</button>
		{/if}
		{#if block.signers.length > 0}
			<Group title={t().block.signers}>
				{#each block.signers as signer (signer)}
					<div class="signer"><AddressLink address={signer} copy /></div>
				{/each}
			</Group>
		{/if}
		<Group title={t().block.proof}>
			<Fact label={t().block.id}>{@render copy(block.id)}</Fact>
			<Fact label={t().block.previous}>
				{#if height > 1}
					<a class="parent" href={href(height - 1)} data-sveltekit-replacestate>
						{formatInteger(height - 1)}
					</a>
				{/if}
				{@render copy(block.parent)}
			</Fact>
			<Fact label={t().block.root}>{@render copy(block.stateRoot)}</Fact>
			<Fact label={t().block.transactionsRoot}>{@render copy(block.transactionsRoot)}</Fact>
			<Fact label={t().block.witnessRoot}>{@render copy(block.witnessRoot)}</Fact>
			<Fact label={t().block.validatorsRoot}>{@render copy(block.validatorsRoot)}</Fact>
			<Fact label={t().block.version}>{block.version}</Fact>
			<Fact label={t().block.signedWith}>ML-DSA-44</Fact>
		</Group>
		<p class="small muted">{t().block.proofNote}</p>
		<ExplorerLink path="/block/{height}" />
	{:else if block === null}
		<p class="muted">{t().block.gone}</p>
		<ExplorerLink path="/block/{height}" />
	{/if}
</Page>

<style>
	.limit {
		padding-bottom: 12px;
	}

	.signer {
		display: flex;
		align-items: center;
		min-height: 42px;
	}

	.parent {
		display: inline-flex;
		align-items: center;
		min-height: 42px;
		margin-right: 8px;
	}
</style>
