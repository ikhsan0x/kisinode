<script lang="ts">
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { cleanAmount, formatAmount, formatDay, nameOf, parseAmount, toUnits } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { ABIS } from '#lib/kit/contracts.ts';
	import { oneWallet } from '#lib/kit/own.svelte.ts';
	import { holdingsOf, paymentOf, proposeCall, proposedIn } from '#lib/kit/shared.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import * as texts from '#lib/kit/texts/shared.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import { changedSince, rememberPaid, type Receiver } from '#lib/nameService.ts';
	import type { Call } from '#lib/node/types.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import Choice from '#lib/ui/Choice.svelte';
	import Execute from '#lib/ui/Execute.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import NameCheck from '#lib/ui/NameCheck.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import { here, isDesktop } from '#lib/view.ts';
	import KitGate from '../KitGate.svelte';
	import PersonField from '../PersonField.svelte';
	import Section from '../Section.svelte';
	import Split from '../Split.svelte';
	import Waiting from '../Waiting.svelte';
	import Payee from './Payee.svelte';
	import Proposed from './Proposed.svelte';

	const text = $derived(pick(texts));
	const params = page.url.searchParams;
	const address = params.get('w') ?? '';
	const found = oneWallet(() => address);
	const wallet = $derived(found.value);
	const holdings = latest(() => holdingsOf(address), { timed: false });

	let receiver = $state.raw<Receiver>();
	// As whoever wants to propose the same again has left it
	let typed = $state((params.get('amount') ?? '').replace('.', settings.stored.decimal));
	/** Address of a token, or nothing for KISI. */
	let chosen = $state(params.get('token') ?? '');
	let days = $state<'3' | '7' | '30'>('7');
	let reviewing = $state.raw<Call>();
	let namesSeen = $state(false);
	let sent = $state('');
	let id = $state<bigint>();

	const holding = $derived(holdings.value?.find(({ token }) => token.address === chosen));
	const unit = $derived(holding?.token.symbol ?? 'KISI');
	const decimals = $derived(holding?.token.decimals ?? 18);
	const balance = $derived(chosen ? (holding?.amount ?? '0') : (wallet?.balance ?? '0'));
	/** Exactly, or `null` if it is no amount. Tokens may have fewer digits. */
	const amount = $derived.by(() => {
		const parsed = parseAmount(typed);
		return parsed && (parsed.split('.')[1]?.length ?? 0) <= decimals ? parsed : null;
	});
	const units = $derived(amount === null ? 0n : toUnits(amount, decimals));
	const over = $derived(units > toUnits(balance, decimals));
	const until = $derived(formatDay(app.now + Number(days) * 86_400, app.now));
	const payment = $derived(receiver ? [{ name: receiver.name, address: receiver.address }] : []);
	const shown = $derived(`${formatAmount(amount ?? '0', 18)} ${unit}`);

	async function review(event: SubmitEvent) {
		event.preventDefault();
		if (!receiver || !amount || units === 0n || over) return;
		const call = await paymentOf(receiver.address, amount, holding?.token ?? null);
		reviewing = proposeCall(address, [call], Number(days));
	}
</script>

{#snippet side()}
	{#if wallet}
		{#if isDesktop()}
			<Section title={nameOf(address)} rows>
				<Fact label={pick(common).balance}>{formatAmount(wallet.balance)} KISI</Fact>
				<Fact label={text.list.howMany}>
					{fill(text.list.ruleShort, wallet.threshold, wallet.owners.length)}
				</Fact>
			</Section>
		{/if}
		<Note>{fill(text.propose.agreesToo, wallet.threshold)}</Note>
	{/if}
{/snippet}

<Page title={text.propose.title} back="{here('/shared/wallet')}?w={address}" wide>
	<KitGate>
		{#if id !== undefined && wallet}
			<Proposed {wallet} {id} title={text.propose.done} {until} />
		{:else if sent}
			<Waiting
				id={sent}
				title={shown}
				note={text.propose.sending}
				ondone={(tx) => (id = proposedIn(tx))}
				onagain={() => (sent = '')}
			/>
		{:else if wallet}
			<Split {side}>
				<form class="stack" onsubmit={review}>
					<PersonField label={t().send.to} initial={params.get('to') ?? ''} without={[address]} bind:receiver />
					<div>
						<label class="label" for="shared-amount">{t().send.amount}</label>
						<div class="amount">
							<input
								id="shared-amount"
								class="field numeric"
								inputmode="decimal"
								autocomplete="off"
								placeholder="0"
								aria-describedby="shared-amount-hint"
								value={typed}
								oninput={(event) => {
									typed = cleanAmount(event.currentTarget.value);
									event.currentTarget.value = typed;
								}}
							/>
							<select class="field" aria-label={text.propose.what} bind:value={chosen}>
								<option value="">KISI</option>
								{#each holdings.value ?? [] as { token } (token.address)}
									<option value={token.address}>{token.symbol}</option>
								{/each}
							</select>
						</div>
						<p id="shared-amount-hint" class={['small', over ? 'error' : 'muted']} role="status">
							{fill(over ? text.propose.over : `${pick(common).balance} {0}`, `${formatAmount(balance, 18)} ${unit}`)}
						</p>
					</div>
					<div>
						<p class="label">{text.propose.days}</p>
						<Choice
							label={text.propose.days}
							options={[
								{ value: '3', label: text.propose.d3 },
								{ value: '7', label: text.propose.d7 },
								{ value: '30', label: text.propose.d30 }
							]}
							value={days}
							onchange={(value) => (days = value)}
						/>
					</div>
					<Note icon="people">{text.propose.reason}</Note>
					<button class="button fit" disabled={!receiver || units === 0n || over}>{t().send.review}</button>
				</form>
			</Split>
		{/if}
	</KitGate>
</Page>

{#if reviewing && receiver && wallet && !sent}
	<Execute
		title={text.propose.reviewTitle}
		submit={text.propose.now}
		steps={[reviewing]}
		abi={ABIS.SharedWallet}
		stay
		check={async () => (namesSeen ? changedSince(payment) : t().names.confirmChanged)}
		onclose={() => (reviewing = undefined)}
		onsent={async (tx) => {
			rememberPaid(payment);
			sent = tx;
		}}
	>
		<p class="big numeric">{shown}</p>
		<div class="card">
			<Payee address={receiver.address} name={receiver.name} />
			<p class="small muted">{t().send.compare}</p>
		</div>
		<Group>
			<Fact label={text.propose.from}>{nameOf(address)}</Fact>
			{#if holding}<Fact label={text.proposal.token}>{holding.token.name}</Fact>{/if}
			<Fact label={text.list.untilLabel}>{fill(text.list.until, until)}</Fact>
		</Group>
		<NameCheck payments={payment} bind:ok={namesSeen} />
		<p class="small muted">{fill(text.propose.agreesToo, wallet.threshold)}</p>
	</Execute>
{/if}

<style>
	.amount {
		display: flex;
		gap: 8px;
	}

	.amount input {
		flex: 1;
		min-width: 0;
		font-size: 20px;
		font-weight: 600;
	}

	.amount select {
		width: auto;
		max-width: 45%;
	}

	.big {
		overflow-wrap: anywhere;
		font-size: 30px;
		font-weight: 700;
		line-height: 1.2;
	}

	#shared-amount-hint {
		margin-top: 6px;
	}

	:global(.desktop) form > .button {
		align-self: flex-start;
	}
</style>
