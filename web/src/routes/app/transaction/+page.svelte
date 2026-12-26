<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { abiFor, explainLog, explainRefusal, functionName, nameFunction } from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import {
		formatAgo,
		formatAmount,
		formatClock,
		formatCost,
		formatDay,
		formatGwei,
		formatInteger,
		formatToken,
		fromUnits,
		isNobody,
		nameOf,
		shortId,
		toUnits
	} from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionDetails } from '#lib/node/types.ts';
	import AddressLink from '#lib/ui/AddressLink.svelte';
	import Countdown from '#lib/ui/Countdown.svelte';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import ExplorerLink from '#lib/ui/ExplorerLink.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import FunctionCall from '#lib/ui/FunctionCall.svelte';
	import GasParts from '#lib/ui/GasParts.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Lattice from '#lib/ui/Lattice.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import SessionFacts from '#lib/ui/SessionFacts.svelte';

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
	const OTHERS = 'transfer call create rotate_key batch sponsored open_session close_session';
	const isStake = (kind: string) => !OTHERS.split(' ').includes(kind);
	/** What a stake has moved, in any direction. */
	const staked = $derived(tx?.returned ?? (tx && tx.value !== '0' ? tx.value : null));
	const heading = $derived.by(() => {
		if (!tx) return '';
		const { transaction } = t();
		if (tx.kind === 'create') return transaction.kinds.create;
		if (isStake(tx.kind)) return tx.from === app.address ? '' : nameOf(tx.from);
		if (tx.steps.length > 0 || tx.kind.endsWith('_session')) {
			return sent ? '' : nameOf(tx.from);
		}
		if (tx.kind === 'rotate_key' || !tx.to) return transaction.rotated;
		if (tx.kind === 'call') return transaction.called(nameOf(tx.to));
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
			{#if isStake(tx.kind)}
				<p class="amount">{t().transaction.kinds[tx.kind]}</p>
				{#if staked}<p class="numeric"><b>{formatAmount(staked, 18)} KISI</b></p>{/if}
			{:else if tx.kind === 'transfer' || tx.value !== '0'}
				<p class="amount numeric">
					{sent && !received ? '−' : received && !sent ? '+' : ''}{formatAmount(tx.value, 18)} KISI
				</p>
			{:else}
				<p class="amount">
					{functionName(tx) ??
						(tx.kind === 'create' && tx.to ? nameOf(tx.to) : t().transaction.kinds[tx.kind])}
				</p>
			{/if}
		</section>
		{#if tx.failed}
			<section class="card" role="status">
				<p class="error"><b>{t().transaction.failedTitle}</b></p>
				{#if details}
					{#await explainRefusal(details, abiFor(tx.to)) then reason}<p>{reason}</p>{/await}
				{/if}
				<p class="muted">{t().transaction.failedText}</p>
			</section>
		{/if}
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
		{#if tx.kind === 'create' && tx.to && !tx.failed}
			<a class="button" href="{resolve('/app/contracts/use')}?a={tx.to}">{t().contracts.use}</a>
		{/if}
		{#if details?.selector}<FunctionCall tx={details} />{/if}
		{#if tx.permissions}
			<Group title={t().transaction.permissions}><SessionFacts permissions={tx.permissions} /></Group>
		{/if}
		{#if tx.steps.length > 0}
			<Group title={t().transaction.steps}>
				{#each tx.steps as step, i (i)}
					<div class="payment numeric">
						<span>
							<span class="muted">{i + 1}.</span>
							<AddressLink address={step.to} />
						</span>
						<span>
							{#if step.selector}
								{#await nameFunction(step.to, step.selector) then text}{text.split('(')[0]}{/await}
							{/if}
							{#if step.value !== '0' || !step.selector}
								<b>{formatAmount(step.value, 18)} KISI</b>
							{/if}
						</span>
					</div>
				{/each}
			</Group>
		{/if}
		{#if tx.tokens.length > 0}
			<Group title={t().transaction.tokens}>
				{#each tx.tokens as payment, i (i)}
					<div class="payment numeric">
						<b>{formatToken(payment, 8)}</b>
						<span class="muted">
							{#if isNobody(payment.from)}
								{t().transaction.minted} <AddressLink address={payment.to} />
							{:else}
								<AddressLink address={payment.from} /> → <AddressLink address={payment.to} />
							{/if}
						</span>
					</div>
				{/each}
			</Group>
		{/if}
		{#if tx.targets.length > 1}
			<Group title={t().stake.validators}>
				{#each tx.targets as [validator, amount] (validator)}
					<div class="payment numeric">
						<AddressLink address={validator} />
						<b>{formatAmount(amount)} KISI</b>
					</div>
				{/each}
			</Group>
		{/if}
		<Group title={t().transaction.details}>
			<Fact label={t().transaction.status}>
				{#if tx.failed}
					<span class="error">{t().transaction.failed}</span>
				{:else if tx.height === null}
					{t().transaction.pending}
				{:else}
					{t().block.after(formatInteger((status?.height ?? tx.height) - tx.height))}
				{/if}
			</Fact>
			{#if tx.height !== null}
				<Fact label={t().transaction.block}>
					<a class="block" href="{resolve('/app/block')}?n={tx.height}">{formatInteger(tx.height)}</a>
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
						: isStake(tx.kind)
							? t().stake.validator
							: t().contracts.contract}><AddressLink address={tx.to} copy /></Fact
				>
			{/if}
			<Fact label={t().transaction.id}><CopyButton text={tx.id} label={shortId(tx.id)} /></Fact>
		</Group>
		<Group title={t().transaction.fee}>
			{#if tx.fee}<Fact label={t().send.fee}>{formatCost(tx.fee)} KISI</Fact>{/if}
			{#if tx.sponsor}
				<Fact label={t().transaction.sponsor}><AddressLink address={tx.sponsor} /></Fact>
			{/if}
			{#if details}
				<Fact label={t().transaction.gas}>
					{t().transaction.gasOf(formatInteger(details.gasUsed), formatInteger(details.gasLimit))}
				</Fact>
				<GasParts {details} />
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
		{#if details?.logs.length}
			<Group title={t().transaction.events}>
				{#each details.logs as log, i (i)}
					{#await explainLog(log) then event}
						<div class="event">
							<p>
								<b>{event?.name ?? t().transaction.unknownEvent}</b>
								<span class="muted"><AddressLink address={log.address} /></span>
							</p>
							{#if event}
								{#each event.args as { name, text } (name)}
									<p class="small"><span class="muted">{name}</span> {text}</p>
								{/each}
							{:else}
								<CopyButton
									text={[...log.topics, log.data].join('\n')}
									label={shortId(log.topics[0] ?? log.data)}
								/>
							{/if}
						</div>
					{/await}
				{/each}
			</Group>
		{/if}
		{#if details}
			<Group title={t().about.technical}>
				{#if details.input}
					<Fact label={t().transaction.input}>
						<CopyButton
							text="0x{details.input}"
							label={t().transaction.bytes(formatInteger(details.input.length / 2))}
						/>
					</Fact>
				{/if}
				<Fact label={t().transaction.nonce}>{formatInteger(tx.nonce)}</Fact>
				<Fact label={t().block.size}>{t().transaction.bytes(formatInteger(details.bytes))}</Fact>
				{#if details.slot !== null}
					<Fact label={t().block.slot}>{formatInteger(details.slot)}</Fact>
				{/if}
				<Fact label={t().transaction.chain}>{details.chainId}</Fact>
				<Fact label={t().block.signedWith}>
					{details.inSession ? t().transaction.sessionKey : 'ML-DSA-44'}
				</Fact>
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
			{#if !details.inSession}
				<p class="small muted">
					{details.publicKey ? t().transaction.keyNote : t().transaction.signatureNote}
				</p>
			{/if}
		{/if}
		{#if tx.height !== null}
			<Note icon="check">{t().transaction.finality}</Note>
			<ExplorerLink path="/tx/{tx.id}" />
		{/if}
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

	.payment,
	.event {
		padding: 9px 0;
	}

	.payment {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		gap: 0 12px;
	}

	b {
		font-weight: 600;
	}

	.event p {
		overflow-wrap: anywhere;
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
