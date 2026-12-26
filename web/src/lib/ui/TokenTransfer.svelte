<script lang="ts">
	/** Sends some units of a token. */
	import { encodeCall, functionsOf, TOKEN } from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import { readAddress } from '#lib/contacts.ts';
	import { formatToken, nameOf, parseAmount, toUnits } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TokenBalance } from '#lib/node/types.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import AddressText from './AddressText.svelte';
	import Execute from './Execute.svelte';
	import Fact from './Fact.svelte';
	import Group from './Group.svelte';

	let { token }: { token: TokenBalance } = $props();

	const transfer = functionsOf(TOKEN.abi).find(({ name }) => name === 'transfer')!;

	let to = $state('');
	let typed = $state('');
	let failure = $state('');
	let payment = $state.raw<{ to: string; units: bigint; input: string }>();

	async function review(event: SubmitEvent) {
		event.preventDefault();
		failure = '';
		const amount = parseAmount(typed);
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
			const { address, hex } = await readAddress(to);
			to = address;
			payment = { to, units, input: encodeCall(transfer, [hex, units]) };
		} catch (error) {
			failure = (error as Error).message;
		}
	}
</script>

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

{#if payment}
	<Execute
		title={t().send.sendTo(nameOf(payment.to))}
		submit={t().send.confirm}
		to={token.address}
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
