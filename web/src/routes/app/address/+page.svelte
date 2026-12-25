<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, formatInteger, shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import ExplorerLink from '#lib/ui/ExplorerLink.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Page from '#lib/ui/Page.svelte';
	import TransferRow from '#lib/ui/TransferRow.svelte';

	const PAGE = 25;
	const asked = $derived(page.url.searchParams.get('a') ?? '');
	let limit = $state(PAGE);

	// A typo in the address is no reason to give up, so it counts as an answer
	const account = latest(() => app.call('account', asked).catch(() => null));
	/** In the format of this site, although links may use the other one. */
	const address = $derived(account.value?.address ?? asked);
	const transactions = latest(() => app.call('transactions', asked, limit).catch(() => []));
	const contact = $derived(settings.stored.contacts.find((known) => known.address === address));
</script>

<Page title={t().address.title} back={resolve('/app/explore')} tab="explore">
	{#if account.value}
		<section class="card">
			<AddressText {address} />
			<CopyButton text={address} label={shortAddress(address)} bare />
		</section>
		<Group>
			<Fact label={t().address.hex}>
				<CopyButton text={account.value.hex} label={shortAddress(account.value.hex)} />
			</Fact>
			{#if account.value.codeBytes !== null}
				<Fact label={t().contracts.contract}>
					<a href="{resolve('/app/contracts/use')}?a={address}">
						{account.value.token
							? `${account.value.token.name} (${account.value.token.symbol})`
							: t().contracts.use}
					</a>
				</Fact>
			{/if}
			<Fact label={t().home.balance}>{formatAmount(account.value.balance)} KISI</Fact>
			<!-- For a contract, the number counts something else -->
			{#if account.value.codeBytes === null}
				<Fact label={t().explore.sent}>{formatInteger(account.value.nonce)}</Fact>
			{/if}
			{#if contact}<Fact label={t().address.contact}>{contact.name}</Fact>{/if}
			{#if address === app.address}
				<Fact label={t().address.owner}><a href={resolve('/app')}>{t().address.you}</a></Fact>
			{/if}
			{#if account.value.role === 'validator'}
				<Fact label={t().node.role}>
					<a href={resolve('/app/validator')}>{t().validator.title}</a>
				</Fact>
			{:else if account.value.role === 'faucet'}
				<Fact label={t().node.role}>{t().address.faucet}</Fact>
			{:else if account.value.role === 'community'}
				<Fact label={t().node.role}>{t().address.community}</Fact>
			{/if}
		</Group>
		{#if transactions.value?.length}
			<Group title={t().explore.latestTransactions}>
				{#each transactions.value as tx (tx.id)}
					<TransferRow {tx} />
				{/each}
			</Group>
			{#if transactions.value.length === limit}
				<button class="button quiet" type="button" onclick={() => (limit += PAGE)}>
					{t().explore.more}
				</button>
			{:else}
				<p class="small muted">{t().explore.onlyRecent}</p>
			{/if}
		{:else if transactions.value}
			<p class="small muted">{t().address.none}</p>
		{/if}
		<ExplorerLink path="/address/{address}" />
	{:else if account.value === null}
		<p class="muted">{t().errors.address_invalid}</p>
	{/if}
</Page>

<style>
	section {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
	}

	a {
		display: inline-flex;
		align-items: center;
		min-height: 42px;
	}
</style>
