<script lang="ts">
	import { resolve } from '$app/paths';
	import { encodeCreate, TOKEN } from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import { createdBy } from '#lib/contracts.ts';
	import { formatAmount, parseAmount, toUnits } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import ContractsSoon from '#lib/ui/ContractsSoon.svelte';
	import Execute from '#lib/ui/Execute.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';

	/** What wallets show of a name and a symbol, see chain/src/token.rs. */
	const MAX_NAME = 40;
	const MAX_SYMBOL = 12;

	let name = $state('');
	let symbol = $state('');
	let typed = $state('');
	let input = $state('');

	const supply = $derived(parseAmount(typed.replace(/[.,\s](?=\d{3})/g, '')));
	const valid = $derived(!!name.trim() && !!symbol.trim() && !!supply && toUnits(supply) > 0n);

	function review(event: SubmitEvent) {
		event.preventDefault();
		if (valid) input = encodeCreate(TOKEN, [name.trim(), symbol.trim(), toUnits(supply!)]);
	}
</script>

<Page title={t().contracts.newToken} back={resolve('/app/contracts')}>
	<ContractsSoon />
	<form class="stack" onsubmit={review}>
		<div>
			<label class="label" for="name">{t().contracts.tokenName}</label>
			<input
				id="name"
				class="field"
				autocomplete="off"
				maxlength={MAX_NAME}
				placeholder="Kopi Susu"
				required
				bind:value={name}
			/>
		</div>
		<div>
			<label class="label" for="symbol">{t().contracts.tokenSymbol}</label>
			<input
				id="symbol"
				class="field"
				autocomplete="off"
				autocapitalize="characters"
				maxlength={MAX_SYMBOL}
				placeholder="KOPI"
				required
				bind:value={symbol}
			/>
		</div>
		<div>
			<label class="label" for="supply">{t().contracts.supply}</label>
			<input
				id="supply"
				class="field"
				inputmode="numeric"
				autocomplete="off"
				maxlength="30"
				placeholder="1000000"
				required
				bind:value={typed}
			/>
		</div>
		<button class="button" disabled={!valid || !app.status?.contracts}>{t().send.review}</button>
	</form>
	<Note>{t().contracts.tokenNote}</Note>
</Page>

{#if input}
	<Execute
		title={t().contracts.newToken}
		submit={t().contracts.create}
		{input}
		onclose={() => (input = '')}
		onsent={(id) => createdBy(id, name.trim(), TOKEN.abi)}
	>
		<Group>
			<Fact label={t().contracts.tokenName}>{name.trim()}</Fact>
			<Fact label={t().contracts.supply}>{formatAmount(supply!, 18)} {symbol.trim()}</Fact>
		</Group>
	</Execute>
{/if}
