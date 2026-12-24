<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { encodeCall, functionsOf, TOKEN } from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import {
		formatAmount,
		formatToken,
		fromUnits,
		nameOf,
		parseAmount,
		parsePaymentLink,
		shortAddress,
		toUnits
	} from '#lib/format.ts';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import Execute from '#lib/ui/Execute.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';

	const transfer = functionsOf(TOKEN.abi).find(({ name }) => name === 'transfer')!;

	const address = $derived(page.url.searchParams.get('a') ?? '');
	const tokens = latest(() => app.call('tokens'), { timed: false });
	const token = $derived(tokens.value?.find((token) => token.address === address));

	let to = $state('');
	let typed = $state('');
	let failure = $state('');
	let payment = $state.raw<{ to: string; units: bigint; input: string }>();

	async function review(event: SubmitEvent) {
		event.preventDefault();
		failure = '';
		const amount = parseAmount(typed);
		if (!token) return;
		if (amount === null || (amount.split('.')[1]?.length ?? 0) > token.decimals) {
			failure = t().errors.bad_amount;
			return;
		}
		const units = toUnits(amount, token.decimals);
		if (units === 0n || units > BigInt(token.units)) {
			failure = units === 0n ? t().errors.bad_amount : t().token.missing(token.symbol);
			return;
		}
		try {
			const receiver = await app.call('readAddress', parsePaymentLink(to).address);
			to = receiver.address;
			payment = {
				to: receiver.address,
				units,
				input: encodeCall(transfer, [receiver.hex, units])
			};
		} catch (error) {
			failure = explain((error as Error).message);
		}
	}
</script>

<Page title={token?.name ?? t().token.title} back={resolve('/app')}>
	{#if token}
		<section>
			<p class="muted">{t().home.balance}</p>
			<p class="balance numeric" data-testid="token-balance">
				{formatAmount(fromUnits(BigInt(token.units), token.decimals), 8)}
				<small>{token.symbol}</small>
			</p>
			<CopyButton text={address} label={shortAddress(address)} />
		</section>
		<form class="stack" onsubmit={review}>
			<div>
				<label class="label" for="to">{t().send.to}</label>
				<input
					id="to"
					class="field"
					autocomplete="off"
					autocapitalize="off"
					spellcheck="false"
					list="contacts"
					placeholder={t().contracts.addressPlaceholder}
					required
					bind:value={to}
				/>
				<datalist id="contacts">
					{#each settings.stored.contacts as contact (contact.address)}
						<option value={contact.address}>{contact.name}</option>
					{/each}
				</datalist>
			</div>
			<div>
				<label class="label" for="amount">{t().send.amount} ({token.symbol})</label>
				<input
					id="amount"
					class="field"
					inputmode="decimal"
					autocomplete="off"
					placeholder="0"
					required
					bind:value={typed}
				/>
			</div>
			{#if failure}<p class="error" role="alert">{failure}</p>{/if}
			<button class="button" disabled={app.status?.syncing}>{t().send.review}</button>
		</form>
		<Group>
			<Row
				icon="code"
				label={t().token.contract}
				href="{resolve('/app/kontrak/pakai')}?a={address}"
			/>
		</Group>
		<Note>{t().token.note}</Note>
	{:else if tokens.value}
		<p class="muted">{t().token.none}</p>
	{/if}
</Page>

{#if payment && token}
	<Execute
		title={t().send.sendTo(nameOf(payment.to))}
		submit={t().send.confirm}
		to={address}
		input={payment.input}
		onclose={() => (payment = undefined)}
	>
		<div class="card">
			<AddressText address={payment.to} />
			<p class="small muted">{t().send.compare}</p>
		</div>
		<Group>
			<Fact label={t().send.amount}>
				{formatToken({ ...token, units: payment.units.toString() }, token.decimals)}
			</Fact>
		</Group>
	</Execute>
{/if}

<style>
	.balance {
		overflow-wrap: anywhere;
		font-size: 32px;
		font-weight: 700;
		line-height: 1.2;
	}

	small {
		color: var(--muted);
		font-size: 17px;
		font-weight: 600;
	}
</style>
