<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { abiFor, explainRefusal } from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import { readReceiver } from '#lib/contacts.ts';
	import { saveCsv } from '#lib/csv.ts';
	import ActivityTable from '#lib/desktop/ActivityTable.svelte';
	import Assets from '#lib/desktop/Assets.svelte';
	import Facts from '#lib/desktop/Facts.svelte';
	import Panel from '#lib/desktop/Panel.svelte';
	import PasteList from '#lib/desktop/PasteList.svelte';
	import PaymentReview from '#lib/desktop/PaymentReview.svelte';
	import WalletTabs from '#lib/desktop/WalletTabs.svelte';
	import { fileName, rowsOf } from '#lib/desktop/activity.ts';
	import { MAX_PAYEES, sumOf, type Payee } from '#lib/desktop/payees.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as texts from '#lib/desktop/texts/wallet.ts';
	import {
		cleanAmount,
		formatAmount,
		formatClock,
		formatCost,
		formatDay,
		fromUnits,
		parseAmount,
		parsePaymentLink,
		shortAddress,
		toUnits
	} from '#lib/format.ts';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import type { Call, SessionOffer } from '#lib/node/types.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Scanner from '#lib/ui/Scanner.svelte';

	interface Row {
		id: number;
		/** What the user typed. */
		to: string;
		/** Empty until that could be read. */
		address: string;
		failure: string;
		typed: string;
	}

	const LATEST = 5;
	/** Nobody types faster than this for long. */
	const PAUSE_MS = 250;

	const canScan = 'BarcodeDetector' in window;
	const text = $derived(pick(texts).send);
	const table = $derived(pick(texts).table);
	const status = $derived(app.status);
	const decimal = $derived(settings.stored.decimal);
	const hidden = $derived(settings.stored.hideBalance);

	let nextId = 0;
	const row = (to = '', amount = '', address = ''): Row => ({
		id: nextId++,
		to,
		address,
		failure: '',
		typed: amount.replace('.', settings.stored.decimal)
	});
	const { searchParams } = page.url;
	const wantedTo = searchParams.get('to') ?? '';
	const contact = settings.stored.contacts.find(({ address }) => address === wantedTo);
	let rows = $state([row(contact?.name ?? wantedTo, searchParams.get('amount') ?? '')]);
	onMount(() => read(rows[0], true));

	let dialog = $state<'paste' | 'scan' | undefined>(
		canScan && searchParams.has('scan') ? 'scan' : undefined
	);
	/** Stays the same while the user looks at it, whatever arrives meanwhile. */
	let reviewed = $state.raw<{ payees: Payee[]; fee: string; session?: SessionOffer }>();

	const isEmpty = ({ to, typed }: Row) => !to.trim() && !typed;
	const amountOf = ({ typed }: Row) => {
		const amount = parseAmount(typed);
		return amount !== null && toUnits(amount) > 0n ? amount : null;
	};
	const used = $derived(rows.filter((row) => !isEmpty(row)));
	const payees = $derived<Payee[]>(
		used.flatMap((row) => {
			const [{ to, address }, amount] = [row, amountOf(row)];
			return address && amount ? [{ to, address, amount }] : [];
		})
	);
	const calls = $derived<Call[]>(payees.map(({ address, amount }) => ({ to: address, value: amount })));
	const sum = $derived(sumOf(payees));
	const complete = $derived(used.length > 0 && payees.length === used.length);

	/** What the network says about exactly these payments. */
	let answer = $state.raw<{
		calls: string;
		fee?: string;
		session?: SessionOffer;
		failure?: string;
	}>();
	const wanted = $derived(complete ? JSON.stringify(calls) : '');
	const known = $derived(answer?.calls === wanted ? answer : undefined);
	const height = $derived(status?.height);
	$effect(() => {
		// The price changes with every block
		void height;
		const asked = wanted;
		if (!asked) return;
		let outdated = false;
		const timer = setTimeout(async () => {
			const next = await ask(JSON.parse(asked) as Call[]);
			if (!outdated) answer = { calls: asked, ...next };
		}, PAUSE_MS);
		return () => {
			outdated = true;
			clearTimeout(timer);
		};
	});

	async function ask(calls: Call[]) {
		try {
			const { fee, session, answer } = await app.call('quote', calls);
			if (answer.success) return { fee: session?.fee ?? fee, session };
			return { failure: await explainRefusal(answer, abiFor(calls[0].to)) };
		} catch (error) {
			return { failure: explain((error as Error).message) };
		}
	}

	/** Known for one person even before the amount. */
	const fee = $derived(answer?.fee ?? (used.length < 2 ? status?.transferFee : undefined));
	const left = $derived(toUnits(status?.available ?? '0') - sum - toUnits(fee ?? '0'));
	const failure = $derived(
		left < 0n && sum > 0n ? t().send.missing(formatCost(fromUnits(-left))) : (known?.failure ?? '')
	);
	const ready = $derived(complete && !failure && !!known?.fee && !status?.syncing);
	const several = $derived(!!status?.sessions);
	const full = $derived(rows.length >= MAX_PAYEES);

	/** `loud` tells what is wrong, which would only disturb while somebody types. */
	async function read(row: Row, loud: boolean) {
		const asked = row.to;
		row.address = row.failure = '';
		if (!asked.trim()) return;
		const { amount } = parsePaymentLink(asked);
		if (amount && !row.typed) row.typed = amount.replace('.', decimal);
		try {
			const address = await readReceiver(asked);
			if (row.to === asked) row.address = address;
		} catch (error) {
			if (loud && row.to === asked) row.failure = (error as Error).message;
		}
	}

	function add() {
		rows.push(row());
		focus(rows.length - 1);
	}

	function remove(row: Row) {
		rows = rows.filter((other) => other !== row);
		if (rows.length === 0) add();
	}

	function focus(index: number) {
		const field = `to-${rows[index].id}`;
		requestAnimationFrame(() => document.getElementById(field)?.focus());
	}

	/** Replaces rows without anything in them. */
	function use(list: Payee[]) {
		const read = list.map(({ to, amount, address }) => row(to, amount, address));
		rows = [...rows.filter((row) => !isEmpty(row)), ...read];
		dialog = undefined;
	}

	function accept(link: string) {
		const free = rows.find(isEmpty) ?? rows[0];
		free.to = link;
		dialog = undefined;
		void read(free, true);
	}

	function sendAll() {
		rows[0].typed = (status?.maxTransfer ?? '0').replace('.', decimal);
	}

	function review(event: SubmitEvent) {
		event.preventDefault();
		if (ready && known?.fee) reviewed = { payees, fee: known.fee, session: known.session };
	}
</script>

{#snippet aside()}
	{#if app.history.length > 0}
		<button
			class="link"
			type="button"
			onclick={() => saveCsv(fileName(), rowsOf(app.history, app.address))}>{table.export}</button
		>
	{/if}
{/snippet}

<Page title={pick(texts).title} wide>
	<WalletTabs />
	<form class="columns send" onsubmit={review}>
		<Panel title={text.title}>
			<div class="scroller">
				<table class="table">
					<thead>
						<tr>
							<th scope="col" class="to">{text.to}</th>
							<th scope="col">{text.address}</th>
							<th scope="col" class="right amount">KISI</th>
							<th scope="col" class="remove"></th>
						</tr>
					</thead>
					<tbody>
						{#each rows as row, i (row.id)}
							<tr>
								<td>
									<input
										id="to-{row.id}"
										class="field"
										list="people"
										autocomplete="off"
										autocapitalize="off"
										spellcheck="false"
										placeholder={text.person}
										aria-label={text.receiver(i + 1)}
										aria-invalid={!!row.failure}
										aria-describedby="address-{row.id}"
										bind:value={row.to}
										oninput={() => read(row, false)}
										onchange={() => read(row, true)}
									/>
								</td>
								<td>
									<span id="address-{row.id}" role="status">
										{#if row.failure}
											<span class="error small">{row.failure}</span>
										{:else if row.address === app.address}
											<span class="muted small">{t().send.toSelf}</span>
										{:else if row.address}
											<span class="mono muted" title={row.address}>{shortAddress(row.address)}</span>
										{/if}
									</span>
								</td>
								<td>
									<input
										class="field value"
										inputmode="decimal"
										autocomplete="off"
										placeholder="0"
										aria-label={text.amountFor(i + 1)}
										value={row.typed}
										oninput={(event) => {
											row.typed = cleanAmount(event.currentTarget.value);
											event.currentTarget.value = row.typed;
										}}
									/>
								</td>
								<td class="remove">
									{#if rows.length > 1 || !isEmpty(row)}
										<button
											class="icon"
											type="button"
											aria-label={text.remove(i + 1)}
											title={text.remove(i + 1)}
											onclick={() => remove(row)}><Icon name="close" size={18} width={1.8} /></button
										>
									{/if}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
			<datalist id="people">
				{#each settings.stored.contacts as { name, address } (address)}
					<option value={name}>{shortAddress(address)}</option>
				{/each}
			</datalist>
			<div class="actions">
				<button
					class="button quiet fit"
					type="button"
					disabled={!several || full}
					aria-describedby={several ? undefined : 'several'}
					onclick={add}><Icon name="plus" size={18} width={1.8} />{text.add}</button
				>
				<button
					class="button quiet fit"
					type="button"
					disabled={!several || full}
					aria-describedby={several ? undefined : 'several'}
					onclick={() => (dialog = 'paste')}><Icon name="copy" size={18} width={1.8} />{text.paste}</button
				>
				{#if canScan}
					<button class="button quiet fit" type="button" onclick={() => (dialog = 'scan')}>
						<Icon name="scan" size={18} width={1.8} />{t().home.scan}
					</button>
				{/if}
				<span class="balance small muted numeric">
					{t().send.balance(hidden ? '••••••' : formatAmount(status?.available ?? '0'))}
					{#if rows.length === 1}
						<button class="link" type="button" onclick={sendAll}>{text.all}</button>
					{/if}
				</span>
			</div>
			{#if status && !several}
				<p id="several" class="small muted soon">
					{status.sessionsFrom
						? text.soon(formatDay(status.sessionsFrom, app.now), formatClock(status.sessionsFrom))
						: text.unavailable}
				</p>
			{/if}
		</Panel>

		<Panel title={text.summary}>
			<div class="summary">
				<Facts>
					<Fact label={text.recipients}>
						{several ? text.of(payees.length, MAX_PAYEES) : payees.length}
					</Fact>
					<Fact label={t().send.amount}>{formatAmount(fromUnits(sum), 18)} KISI</Fact>
					<Fact label={t().send.fee}>{fee ? text.about(formatCost(fee)) : '–'}</Fact>
					<Fact label={text.left}>
						{hidden ? '••••••' : left < 0n ? '–' : `${formatAmount(fromUnits(left))} KISI`}
					</Fact>
				</Facts>
				{#if failure}
					<p class="error small" role="alert">{failure}</p>
				{:else if payees.length > 1}
					<p class="together">{text.together(payees.length)}</p>
				{/if}
				<button class="button" disabled={!ready}>
					{status?.syncing ? t().send.busy : text.review}
				</button>
			</div>
		</Panel>
	</form>

	<div class="columns below">
		<Assets onsend={() => focus(0)} />
		<Panel title={pick(texts).activity} {aside}>
			{#if app.history.length > 0}
				<ActivityTable transactions={app.history.slice(0, LATEST)} />
			{:else}
				<p class="muted">{t().history.empty}</p>
			{/if}
		</Panel>
	</div>
</Page>

{#if dialog === 'paste'}
	<PasteList others={used.length} onuse={use} onclose={() => (dialog = undefined)} />
{:else if dialog === 'scan'}
	<Dialog label={t().scan.title} onclose={() => (dialog = undefined)}>
		<Scanner onscan={accept} />
	</Dialog>
{:else if reviewed}
	<PaymentReview {...reviewed} onclose={() => (reviewed = undefined)} />
{/if}

<style>
	.send {
		--columns: minmax(0, 2.05fr) minmax(300px, 1fr);
	}

	.below {
		--columns: minmax(0, 3fr) minmax(0, 4fr);
	}

	.to {
		width: 38%;
	}

	.amount {
		width: 28%;
	}

	.remove {
		width: 40px;
		padding-inline: 0 !important;
		text-align: right !important;
	}

	td .field {
		width: 100%;
		min-width: 130px;
		min-height: 40px;
		border-radius: 9px;
	}

	.value {
		font: 600 15px var(--mono);
		text-align: right;
	}

	.icon {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 40px;
		height: 40px;
		margin-right: -11px;
		color: var(--muted);
	}

	.icon:hover {
		color: var(--text);
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 10px;
		margin-top: 14px;
	}

	.balance {
		margin-left: auto;
	}

	.balance .link {
		margin-left: 6px;
		font-size: 13px;
	}

	.soon {
		margin-top: 10px;
	}

	.summary {
		display: flex;
		flex-direction: column;
		gap: 12px;
		height: calc(100% - 28px);
		margin-top: -8px;
	}

	.summary .button {
		margin-top: auto;
	}

	.together {
		padding: 12px 14px;
		border-radius: 10px;
		background: var(--cell);
		font-size: 14px;
	}
</style>
