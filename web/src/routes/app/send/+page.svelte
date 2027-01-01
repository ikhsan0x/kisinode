<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { abiFor, explainRefusal } from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import { readAddress } from '#lib/contacts.ts';
	import { changedSince, rememberPaid, type Receiver } from '#lib/nameService.ts';
	import {
		cleanAmount,
		formatAmount,
		formatCost,
		fromUnits,
		nameOf,
		parseAmount,
		parsePaymentLink,
		toUnits
	} from '#lib/format.ts';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import type { Call, SessionOffer } from '#lib/node/types.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { here } from '#lib/view.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import Approve from '#lib/ui/Approve.svelte';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import NameCheck from '#lib/ui/NameCheck.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Scanner from '#lib/ui/Scanner.svelte';

	const canScan = 'BarcodeDetector' in window;
	const params = page.url.searchParams;

	let to = $state(params.get('to') ?? '');
	/** What the user typed, with the decimal separator of their choice. */
	let typed = $state('');
	let addressError = $state('');
	let scanning = $state(canScan && params.has('scan'));
	let reviewing = $state(false);
	/** A contract that receives KISI may need more gas than anybody else. */
	let fee = $state('0');
	let session = $state.raw<SessionOffer>();
	/** What the field says, once it has been read. */
	let receiver = $state.raw<Receiver & { typed: string }>();
	let namesSeen = $state(false);

	const status = $derived(app.status);
	const decimal = $derived(settings.stored.decimal);
	const keys = $derived(['1', '2', '3', '4', '5', '6', '7', '8', '9', decimal, '0', 'erase']);
	const amount = $derived(parseAmount(typed));
	const units = $derived(amount === null ? 0n : toUnits(amount));
	const missing = $derived(status ? units - toUnits(status.maxTransfer) : 0n);
	const total = $derived(units + toUnits(fee));
	const read = $derived(receiver?.typed === to ? receiver : undefined);
	const address = $derived(read?.address ?? to);
	const name = $derived(read?.name);
	const calls: Call[] = $derived([{ to: address, value: amount ?? '0' }]);
	const ready = $derived(
		to !== '' && !addressError && units > 0n && missing <= 0n && !!status && !status.syncing
	);

	function press(key: string) {
		typed = key === 'erase' ? typed.slice(0, -1) : cleanAmount(typed + key);
	}

	function use(value: string) {
		typed = value.replace('.', decimal);
	}

	function share(percent: bigint) {
		const available = toUnits(status?.maxTransfer ?? '0');
		// Whole ten-thousandths are easier to read. Everything has to be exact
		const part = (available * percent) / 100n;
		use(fromUnits(percent === 100n ? part : part - (part % 10n ** 14n)));
	}

	function accept(text: string) {
		const link = parsePaymentLink(text);
		to = link.address;
		if (link.amount) use(link.amount);
		scanning = false;
		void check();
	}

	async function check() {
		addressError = '';
		to = parsePaymentLink(to).address;
		if (!to) return;
		try {
			const found = await readAddress(to);
			// A name stays in the field, with its address below
			if (!found.name) to = found.address;
			receiver = { ...found, typed: to };
		} catch (error) {
			addressError = (error as Error).message;
		}
	}

	async function review() {
		await check();
		if (!ready || amount === null) return;
		try {
			const quote = await app.call('quote', calls);
			if (quote.answer.success) {
				session = quote.session;
				fee = session?.fee ?? quote.fee;
				reviewing = true;
			} else {
				addressError = await explainRefusal(quote.answer, abiFor(address));
			}
		} catch (error) {
			addressError = explain((error as Error).message);
		}
	}

	const stillThere = () => changedSince([{ name, address }]);

	async function sent(id: string) {
		rememberPaid([{ name, address }]);
		await goto(`${here('/transaction')}?id=${id}`, { replaceState: true });
	}
</script>

{#snippet footer()}
	<p class="fee muted numeric">
		<span>{t().send.fee}</span>
		<span>{t().send.about(formatCost(status?.transferFee ?? '0'))}</span>
	</p>
	<button class="button" type="button" disabled={!ready} onclick={review}>
		{status?.syncing ? t().send.busy : t().send.review}
	</button>
{/snippet}

<Page title={t().send.title} back={here('')} {footer}>
	<section>
		<label class="label" for="to">{t().send.to}</label>
		<div class="address field">
			<input
				id="to"
				autocomplete="off"
				autocapitalize="off"
				spellcheck="false"
				placeholder={t().send.addressPlaceholder}
				aria-describedby="to-hint"
				bind:value={to}
				onchange={check}
			/>
			{#if canScan}
				<button
					class="icon-button"
					type="button"
					aria-label={t().send.scan}
					onclick={() => (scanning = true)}><Icon name="scan" /></button
				>
			{/if}
		</div>
		<p id="to-hint" class={['small', addressError && 'error']} role="status">
			{addressError || (address === app.address ? t().send.toSelf : '')}
		</p>
		{#if name}<AddressText {address} />{/if}
		<div class="chips">
			{#each settings.stored.contacts.slice(0, 6) as contact (contact.address)}
				<button
					type="button"
					aria-pressed={to === contact.address}
					onclick={() => {
						to = contact.address;
						addressError = '';
					}}
				>
					{#if to === contact.address}<Icon name="check" size={14} width={3} />{/if}
					{contact.name}
				</button>
			{/each}
			<a href={here('/settings/contacts')}>{t().send.contacts}</a>
		</div>
	</section>

	<section class="amount">
		<label class="hidden" for="amount">{t().send.amount}</label>
		<div class={['value', missing > 0n && 'error']}>
			<!-- The keys below replace the keyboard of a phone -->
			<input
				id="amount"
				inputmode="none"
				autocomplete="off"
				placeholder="0"
				style:width="{Math.max(1, typed.length) + 0.3}ch"
				value={typed}
				oninput={(event) => {
					typed = cleanAmount(event.currentTarget.value);
					event.currentTarget.value = typed;
				}}
			/>
			<span class="muted">KISI</span>
		</div>
		<p class={['numeric', missing > 0n ? 'error' : 'muted']} role="status">
			{missing > 0n
				? t().send.missing(formatCost(fromUnits(missing)))
				: t().send.balance(formatAmount(status?.available ?? '0'))}
		</p>
		<div class="shares">
			<button type="button" onclick={() => share(25n)}>25%</button>
			<button type="button" onclick={() => share(50n)}>50%</button>
			<button type="button" onclick={() => share(100n)}>{t().common.all}</button>
		</div>
	</section>

	<div class="keys">
		{#each keys as key (key)}
			<button type="button" aria-label={key === 'erase' ? t().send.erase : key} onclick={() => press(key)}>
				{#if key === 'erase'}<Icon name="erase" size={24} />{:else}{key}{/if}
			</button>
		{/each}
	</div>
</Page>

{#if scanning}
	<Dialog label={t().scan.title} onclose={() => (scanning = false)}>
		<Scanner onscan={accept} />
	</Dialog>
{/if}

{#if reviewing && status && amount !== null}
	<Dialog label={t().send.review} onclose={() => (reviewing = false)}>
		<div class="review-head">
			<div>
				<p class="muted">{t().send.sendTo(name ?? nameOf(address))}</p>
				<p class="big numeric">{formatAmount(amount, 18)} KISI</p>
			</div>
			<button class="link" type="button" onclick={() => (reviewing = false)}>{t().send.change}</button>
		</div>
		<div class="card">
			<AddressText {address} />
			<p class="small muted">{t().send.compare}</p>
		</div>
		<Group>
			<Fact label={t().send.fee}>{t().send.about(formatCost(fee))}</Fact>
			<Fact label={t().send.total}>{formatCost(fromUnits(total))} KISI</Fact>
			<Fact label={t().send.remaining}>
				{formatAmount(fromUnits(toUnits(status.available) - total))} KISI
			</Fact>
		</Group>
		{#if status.peers === 0}<Note>{t().send.offline}</Note>{/if}
		<NameCheck payments={[{ name, address }]} bind:ok={namesSeen} />
		{#if namesSeen}
			<Approve {calls} {fee} {session} submit={t().send.confirm} check={stillThere} onsent={sent} />
		{/if}
		<p class="small muted center">{t().send.final}</p>
	</Dialog>
{/if}

<style>
	.address {
		display: flex;
		align-items: center;
		padding-right: 4px;
	}

	.address:focus-within {
		outline: 2px solid var(--text);
		outline-offset: 2px;
	}

	.address input {
		flex: 1;
		min-width: 0;
		padding: 0;
		border: 0;
		outline: 0;
		background: none;
		font-family: var(--mono);
		text-overflow: ellipsis;
	}

	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
		margin-top: 8px;
	}

	.chips > * {
		display: flex;
		align-items: center;
		gap: 6px;
		min-height: 38px;
		padding: 0 12px;
		border: 1px solid var(--line);
		border-radius: 9px;
		font-size: 14px;
		font-weight: 500;
	}

	.chips a {
		border-color: transparent;
		text-decoration: none;
	}

	.chips [aria-pressed='true'] {
		border-color: var(--accent);
	}

	.amount {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 4px;
		padding-top: 8px;
	}

	.value {
		display: flex;
		align-items: baseline;
		gap: 8px;
		max-width: 100%;
		font-weight: 600;
	}

	.value input {
		max-width: 100%;
		min-width: 1ch;
		padding: 0;
		border: 0;
		outline: 0;
		background: none;
		font-family: var(--mono);
		font-size: 40px;
		font-weight: 600;
		line-height: 1.2;
		text-align: right;
	}

	.shares {
		display: flex;
		gap: 8px;
		margin-top: 8px;
	}

	.shares button {
		min-height: 38px;
		padding: 0 14px;
		border-radius: 9px;
		background: var(--cell);
		font-size: 14px;
		font-weight: 500;
	}

	.keys {
		display: grid;
		grid-template-columns: repeat(3, 1fr);
		gap: 6px;
		margin-top: auto;
	}

	.keys button {
		display: flex;
		align-items: center;
		justify-content: center;
		min-height: 50px;
		border-radius: 10px;
		background: var(--panel);
		font-size: 22px;
		font-weight: 500;
	}

	.keys button:active {
		background: var(--cell);
	}

	.fee {
		display: flex;
		justify-content: space-between;
		font-size: 14px;
	}

	/* All keys have to fit on short phones as well */
	@media (max-height: 720px) {
		.amount {
			margin-top: -14px;
			padding-top: 0;
		}

		.value input {
			font-size: 32px;
		}

		.shares {
			margin-top: 0;
		}

		.keys button {
			min-height: 40px;
		}

		.fee {
			margin: -8px 0 -4px;
		}
	}

	.review-head {
		display: flex;
		justify-content: space-between;
	}

	.big {
		overflow-wrap: anywhere;
		font-size: 30px;
		font-weight: 700;
		line-height: 1.2;
	}

	.link {
		min-width: 44px;
		height: 44px;
		color: var(--accent);
		font-weight: 500;
	}

	.center {
		text-align: center;
	}

	.hidden {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
	}
</style>
