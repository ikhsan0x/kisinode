<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import {
		formatAgo,
		formatAmount,
		formatClock,
		formatCost,
		formatDay,
		formatGwei,
		formatInteger,
		fromUnits,
		nameOf,
		shortId,
		toUnits
	} from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionDetails } from '#lib/node/types.ts';
	import AddressLink from '#lib/ui/AddressLink.svelte';
	import Countdown from '#lib/ui/Countdown.svelte';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Lattice from '#lib/ui/Lattice.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';

	const id = $derived(page.url.searchParams.get('id') ?? '');
	let found = $state.raw<TransactionDetails | null>();
	const height = $derived(app.status?.height);

	// Asks again with every block, since the transaction may be in it
	$effect(() => {
		void height;
		app.call('transaction', id).then((tx) => (found = tx), () => (found = null));
	});

	const status = $derived(app.status);
	/** Missing for a moment, while the history already knows the basics. */
	const details = $derived(found?.id === id ? found : undefined);
	const tx = $derived(details ?? app.history.find((tx) => tx.id === id) ?? found);
	const sent = $derived(tx?.from === app.address);
	const received = $derived(tx?.to === app.address);
	const heading = $derived.by(() => {
		if (!tx) return '';
		const { transaction } = t();
		if (tx.kind !== 'transfer' || !tx.to) return transaction.rotated;
		if (sent && received) return transaction.self;
		if (sent) return transaction.sent(nameOf(tx.to));
		if (received) return transaction.received(nameOf(tx.from));
		return transaction.between(nameOf(tx.from), nameOf(tx.to));
	});
</script>

<Page title={t().transaction.title} back={resolve('/app')} tab={sent || received ? 'home' : 'explore'}>
	{#if tx}
		<section>
			<p class="muted">{heading}</p>
			<p class="amount numeric">
				{sent && !received ? '−' : received && !sent ? '+' : ''}{formatAmount(tx.value, 18)} KISI
			</p>
		</section>
		<section class="card stack">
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
			<Lattice slots={app.slots} rows={2} />
		</section>
		<Group title={t().transaction.details}>
			<Fact label={t().transaction.status}>
				{#if tx.height === null}
					{t().transaction.pending}
				{:else}
					{t().block.after(formatInteger((status?.height ?? tx.height) - tx.height))}
				{/if}
			</Fact>
			{#if tx.height !== null}
				<Fact label={t().transaction.block}>
					<a class="block" href="{resolve('/app/blok')}?n={tx.height}">{formatInteger(tx.height)}</a>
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
				<Fact label={t().transaction.to}><AddressLink address={tx.to} copy /></Fact>
			{/if}
			<Fact label={t().transaction.id}><CopyButton text={tx.id} label={shortId(tx.id)} /></Fact>
		</Group>
		<Group title={t().transaction.fee}>
			{#if tx.fee}<Fact label={t().send.fee}>{formatCost(tx.fee)} KISI</Fact>{/if}
			{#if details}
				<Fact label={t().transaction.gas}>
					{t().transaction.gasOf(formatInteger(details.gasUsed), formatInteger(details.gasLimit))}
				</Fact>
			{/if}
			{#if tx.gasPrice}
				<Fact label={t().transaction.gasPrice}>{formatGwei(tx.gasPrice)}</Fact>
			{/if}
			{#if details}
				{#if details.baseFee && tx.gasPrice}
					<Fact label={t().block.baseFee}>{formatGwei(details.baseFee)}</Fact>
					<Fact label={t().transaction.tip}>
						{formatGwei(fromUnits(toUnits(tx.gasPrice) - toUnits(details.baseFee)))}
					</Fact>
				{/if}
				<Fact label={t().transaction.maxFee}>{formatGwei(details.maxFee)}</Fact>
			{/if}
		</Group>
		{#if details}
			<Group title={t().about.technical}>
				<Fact label={t().transaction.nonce}>{formatInteger(tx.nonce)}</Fact>
				<Fact label={t().block.size}>{t().transaction.bytes(formatInteger(details.bytes))}</Fact>
				{#if details.slot !== null}
					<Fact label={t().block.slot}>{formatInteger(details.slot)}</Fact>
				{/if}
				<Fact label={t().transaction.chain}>{details.chainId}</Fact>
				<Fact label={t().block.signedWith}>ML-DSA-44</Fact>
				{#if details.signature}
					<Fact label={t().transaction.signature}>
						<CopyButton text={details.signature} label={shortId(details.signature)} />
					</Fact>
				{/if}
				{#if details.publicKey}
					<Fact label={t().transaction.publicKey}>
						<CopyButton text={details.publicKey} label={shortId(details.publicKey)} />
					</Fact>
				{/if}
			</Group>
			<p class="small muted">
				{details.publicKey ? t().transaction.keyNote : t().transaction.signatureNote}
			</p>
		{/if}
		{#if tx.height !== null}<Note icon="check">{t().transaction.finality}</Note>{/if}
	{:else if tx === null}
		<p class="muted">{t().transaction.notFound}</p>
	{/if}
</Page>

<style>
	.amount {
		overflow-wrap: anywhere;
		font-size: 32px;
		font-weight: 700;
		line-height: 1.2;
	}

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

	.block {
		display: inline-flex;
		align-items: center;
		min-height: 42px;
	}
</style>
