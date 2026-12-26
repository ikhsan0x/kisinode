<script lang="ts">
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import { shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import { here } from '#lib/view.ts';
	import AddressFacts from '#lib/ui/details/AddressFacts.svelte';
	import AddressText from '#lib/ui/AddressText.svelte';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import ExplorerLink from '#lib/ui/ExplorerLink.svelte';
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
</script>

<Page title={t().address.title} back={here('/explore')} tab="explore">
	{#if account.value}
		<section class="card">
			<AddressText {address} />
			<CopyButton text={address} label={shortAddress(address)} bare />
		</section>
		<Group><AddressFacts account={account.value} /></Group>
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
</style>
