<script lang="ts">
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { formatAmount, formatDay, formatUntil, nameOf, toUnits } from '#lib/format.ts';
	import { ABIS } from '#lib/kit/contracts.ts';
	import * as shared from '#lib/kit/shared.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import * as texts from '#lib/kit/texts/shared.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import type { Call } from '#lib/node/types.ts';
	import Execute from '#lib/ui/Execute.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { here, isDesktop } from '#lib/view.ts';
	import KitGate from '../KitGate.svelte';
	import Result from '../Result.svelte';
	import Section from '../Section.svelte';
	import Split from '../Split.svelte';
	import Waiting from '../Waiting.svelte';
	import Warning from '../Warning.svelte';
	import DeedDetails from './DeedDetails.svelte';
	import OtherWays from './OtherWays.svelte';
	import Votes from './Votes.svelte';

	type Deed = shared.Deed;
	type Act = 'agree' | 'agreePay' | 'pay' | 'takeBack' | 'cancel' | 'sendSign';

	/** Seconds until the server surely knows a new proposal. */
	const PATIENCE = 15;
	const opened = app.now;

	const text = $derived(pick(texts));
	const params = $derived(page.url.searchParams);
	const address = $derived(params.get('w') ?? '');
	const number = $derived(/^\d{1,18}$/.test(params.get('id') ?? '') ? BigInt(params.get('id')!) : 0n);

	async function load(address: string, id: bigint) {
		const wallet = await shared.walletAt(address).catch(() => null);
		const proposal = wallet && id > 0n ? await shared.oneProposal(wallet, id) : null;
		if (!wallet || !proposal) return { wallet, proposal: null, deeds: [] as Deed[], lacking: null };
		const deeds = await Promise.all((proposal.calls ?? []).map((call) => shared.deedOf(address, call)));
		return { wallet, proposal, deeds, lacking: await lackingFor(address, deeds) };
	}

	/** The balance that is too small for the payments, as people read it. */
	async function lackingFor(wallet: string, deeds: Deed[]): Promise<string | null> {
		const needed = new Map<string, { token: (Deed & { kind: 'pay' })['token']; units: bigint }>();
		for (const deed of deeds) {
			if (deed.kind === 'people') continue;
			const token = deed.kind === 'pay' ? deed.token : null;
			const key = token?.address ?? '';
			const units = toUnits(deed.kind === 'pay' ? deed.amount : deed.value, token?.decimals);
			needed.set(key, { token, units: (needed.get(key)?.units ?? 0n) + units });
		}
		for (const { token, units } of needed.values()) {
			const balance = await shared.balanceOf(wallet, token);
			if (toUnits(balance, token?.decimals) < units) return `${formatAmount(balance, 18)} ${token?.symbol ?? 'KISI'}`;
		}
		return null;
	}

	const found = latest(() => load(address, number), { timed: false });
	// Only times, so nobody has to wait for the server
	const told = latest(() => shared.storyOf(address, number).catch(() => undefined), { timed: false });

	const wallet = $derived(found.value?.wallet);
	const proposal = $derived(found.value?.proposal);
	const deeds = $derived(found.value?.deeds ?? []);
	const lacking = $derived(found.value?.lacking);
	const phase = $derived(proposal?.state);
	const isOwner = $derived(!!wallet?.owners.includes(app.address));
	const hasAgreed = $derived(!!proposal?.approved.includes(app.address));
	const canAgree = $derived(phase === 'open' && isOwner && !hasAgreed && !!proposal?.calls);
	const isLast = $derived(!!wallet && !!proposal && proposal.approved.length + 1 >= wallet.threshold);
	const isOdd = $derived(deeds.some(({ kind }) => kind === 'other'));
	const payment = $derived(deeds.length === 1 && deeds[0].kind === 'pay' ? deeds[0] : undefined);
	const isOpen = $derived(phase === 'open' || phase === 'ready');
	const shown = $derived(
		payment ? `${formatAmount(payment.amount, 18)} ${payment.token?.symbol ?? 'KISI'}` : ''
	);
	const paysNow = $derived(payment ? text.proposal.pay : text.proposal.do);
	const agreesAndPays = $derived(payment ? text.proposal.agreePay : text.proposal.agreeDo);
	const ended = $derived(told.value?.executed ? formatUntil(told.value.executed, app.now) : '');
	const until = $derived(proposal ? formatUntil(proposal.deadline, app.now) : '');

	let understood = $state(false);
	let act = $state<Act>();
	/** A signature of somebody else that is about to be sent. */
	let signed = $state.raw<{ call: Call; owner: string }>();
	let sent = $state('');

	const titles = $derived<Record<Act, string>>({
		agree: text.proposal.agree,
		agreePay: agreesAndPays,
		pay: paysNow,
		takeBack: hasAgreed ? text.proposal.takeBack : text.proposal.takeBackSign,
		cancel: text.proposal.cancel,
		sendSign: text.proposal.sendSign
	});
	const steps = $derived.by((): Call[] => {
		if (!act || !proposal) return [];
		const approve = shared.approveCall(address, proposal.id);
		switch (act) {
			case 'agree':
				return [approve];
			case 'agreePay':
				return [approve, shared.executeCall(address, proposal)];
			case 'pay':
				return [shared.executeCall(address, proposal)];
			case 'takeBack':
				return [shared.revokeCall(address, proposal.id)];
			case 'cancel':
				return [shared.cancelCall(address, proposal.id)];
			case 'sendSign':
				return [signed!.call];
		}
	});
	const pays = $derived(act === 'pay' || act === 'agreePay');

	const again = $derived.by(() => {
		if (!payment) return undefined;
		const query = new URLSearchParams({ w: address, to: payment.to, amount: payment.amount });
		if (payment.token) query.set('token', payment.token.address);
		return `${here('/shared/propose')}?${query}`;
	});
</script>

{#snippet exact()}
	{#if proposal && !proposal.calls && app.now - opened < PATIENCE}
		<p class="muted" role="status">{text.proposal.looking}</p>
	{:else if proposal && !proposal.calls}
		<Warning title={text.proposal.unknownTitle}><p>{text.proposal.unknownText}</p></Warning>
	{:else if wallet && proposal}
		{#if isOdd && isOpen}
			<Warning title={text.proposal.oddTitle}><p>{text.proposal.oddText}</p></Warning>
		{/if}
		{#each deeds as deed, i (i)}
			<Section title={i === 0 ? text.proposal.exact : undefined} rows>
				<DeedDetails {deed} owners={wallet.owners} />
			</Section>
		{/each}
	{/if}
{/snippet}

{#snippet agreeing()}
	{#if isOdd}
		<label class="tick"><input type="checkbox" bind:checked={understood} /><span>{text.proposal.oddCheck}</span></label>
	{/if}
	{#if isLast && !isOdd && !lacking}
		<button class="button fit" type="button" onclick={() => (act = 'agreePay')}>
			<Icon name="check" size={18} />{agreesAndPays}
		</button>
		<button class="button quiet fit" type="button" onclick={() => (act = 'agree')}>{text.proposal.onlyAgree}</button>
	{:else}
		<button class="button fit" type="button" disabled={isOdd && !understood} onclick={() => (act = 'agree')}>
			<Icon name="check" size={18} />{text.proposal.agree}
		</button>
	{/if}
{/snippet}

{#snippet paying()}
	{#if lacking}
		<a class="button fit" href="{here('/shared/wallet')}?w={address}&payin=1">
			<Icon name="down" size={18} />{text.list.putIn}
		</a>
	{:else}
		{#if isOdd}
			<label class="tick"><input type="checkbox" bind:checked={understood} /><span>{text.proposal.oddCheck}</span></label>
		{/if}
		<button class="button fit" type="button" disabled={isOdd && !understood} onclick={() => (act = 'pay')}>
			<Icon name="up" size={18} />{paysNow}
		</button>
	{/if}
{/snippet}

{#snippet buttons()}
	<div class="buttons">
		{#if canAgree}{@render agreeing()}{:else if phase === 'ready' && isOwner && proposal?.calls}{@render paying()}{/if}
	</div>
{/snippet}

{#snippet side()}
	{#if wallet && proposal && isOpen}
		<Votes {wallet} {proposal} story={told.value} />
		<Note icon="clock">{fill(text.list.until, until)}</Note>
	{/if}
{/snippet}

{#snippet repeat()}
	{#if isOwner && again}<a class="button quiet fit" href={again}>{text.proposal.again}</a>{/if}
{/snippet}

{#snippet outcome()}
	{#if phase === 'executed'}
		<Result kind="good" title={payment ? fill(text.proposal.paidTitle, shown) : text.proposal.doneTitle}>
			{#if told.value?.executed}
				<p>{payment ? fill(text.proposal.paidText, nameOf(payment.to), ended) : ended}</p>
			{/if}
		</Result>
	{:else if phase === 'expired' && proposal}
		<Result kind="unsure" icon="clock" title={text.proposal.endedTitle} actions={repeat}>
			<p>{fill(text.proposal.endedText, formatDay(proposal.deadline, app.now))}</p>
		</Result>
	{:else if phase === 'cancelled' && proposal}
		<Result
			kind="unsure"
			icon="close"
			title={fill(text.proposal.canceledTitle, proposal.by ? nameOf(proposal.by) : '…')}
		>
			<p>{text.proposal.canceledText}</p>
		</Result>
	{:else if phase === 'outdated'}
		<Result kind="unsure" icon="people" title={text.proposal.oldTitle} actions={repeat}>
			<p>{text.proposal.oldText}</p>
		</Result>
	{:else if lacking && (phase === 'ready' || (canAgree && isLast))}
		<Result kind="bad" title={fill(text.proposal.short, lacking)}><p>{text.proposal.shortText}</p></Result>
	{:else if phase === 'ready'}
		<Result kind="good" title={text.proposal.ready}><p>{fill(text.proposal.readyText, until)}</p></Result>
	{:else if hasAgreed && wallet && proposal}
		<Result kind="unsure" icon="clock" title={text.proposal.youAgreed}>
			<p>{fill(text.list.needs, wallet.threshold - proposal.approved.length)}. {fill(text.list.until, until)}.</p>
		</Result>
	{/if}
{/snippet}

<Page
	title={fill(text.proposal.title, number)}
	back="{here('/shared/wallet')}?w={address}"
	wide
	footer={!isDesktop() && !sent && (canAgree || (phase === 'ready' && isOwner)) ? buttons : undefined}
>
	<KitGate>
		{#if found.value && !wallet}
			<Result kind="bad" title={nameOf(address)}><p>{text.list.notReal}</p></Result>
		{:else if found.value && !proposal}
			<Result kind="unsure" title={text.proposal.missing} />
		{:else if sent}
			<Waiting
				id={sent}
				title={shown || fill(text.proposal.title, number)}
				note={act === 'agreePay' && payment ? text.proposal.agreeing : act && titles[act]}
				ondone={() => {
					sent = '';
					act = undefined;
				}}
				onagain={() => {
					sent = '';
					act = undefined;
				}}
			/>
		{:else if wallet && proposal}
			<Split {side}>
				{@render outcome()}
				{@render exact()}
				{#if isDesktop()}{@render buttons()}{/if}
				{#if !isOwner}<Note>{text.proposal.notYours}</Note>{/if}
				{#if canAgree}
					{#if isLast && payment && !lacking}<Note>{fill(text.proposal.agreePayNote, shown)}</Note>{/if}
					{#if proposal.by}<Note icon="help">{fill(text.proposal.ask, nameOf(proposal.by))}</Note>{/if}
				{/if}
				{#if isOwner && isOpen}
					<Section rows>
						<!-- A signature that somebody else has does not show on the chain -->
						<Row
							icon="erase"
							label={hasAgreed ? text.proposal.takeBack : text.proposal.takeBackSign}
							note={hasAgreed ? text.proposal.takeBackText : text.proposal.takeBackSignText}
							onclick={() => (act = 'takeBack')}
						/>
						{#if hasAgreed && proposal.by === app.address}
							<Row
								icon="close"
								label={text.proposal.cancel}
								note={text.proposal.cancelText}
								onclick={() => (act = 'cancel')}
							/>
						{/if}
					</Section>
				{/if}
				{#if isOwner && phase === 'open' && proposal.calls && !isOdd}
					<OtherWays
						{wallet}
						{proposal}
						signs={!hasAgreed}
						onsend={(call, owner) => {
							signed = { call, owner };
							act = 'sendSign';
						}}
					/>
				{/if}
			</Split>
		{/if}
	</KitGate>
</Page>

{#if act && wallet && !sent}
	<Execute
		title={titles[act]}
		submit={act === 'cancel' ? text.proposal.cancelNow : titles[act]}
		{steps}
		abi={ABIS.SharedWallet}
		stay
		final={pays ? t().send.final : undefined}
		onclose={() => {
			if (!sent) act = undefined;
		}}
		onsent={async (id) => {
			sent = id;
		}}
	>
		{#if act === 'takeBack'}
			<p class="muted">{hasAgreed ? text.proposal.takeBackText : text.proposal.takeBackSignText}</p>
		{:else if act === 'cancel'}
			<p class="muted">{text.proposal.cancelText}</p>
		{:else}
			{#each deeds as deed, i (i)}<div class="card deed"><DeedDetails {deed} owners={wallet.owners} /></div>{/each}
			{#if signed && act === 'sendSign'}<p>{text.proposal.pasteFrom}: <b>{nameOf(signed.owner)}</b></p>{/if}
			{#if !pays}<p class="small muted">{text.proposal.onlyAgreeNote}</p>{/if}
		{/if}
	</Execute>
{/if}

<style>
	.buttons {
		display: flex;
		flex-direction: column;
		gap: 10px;
	}

	:global(.desktop) .buttons {
		flex-flow: row wrap;
	}

	.tick {
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 44px;
		font-weight: 500;
	}

	.tick input {
		flex: none;
		width: 22px;
		height: 22px;
		accent-color: var(--accent);
	}

	.deed {
		padding-block: 4px;
	}
</style>
