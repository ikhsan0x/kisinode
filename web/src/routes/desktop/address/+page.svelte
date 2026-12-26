<script lang="ts">
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import Facts from '#lib/desktop/Facts.svelte';
	import Panel from '#lib/desktop/Panel.svelte';
	import TransactionTable from '#lib/desktop/TransactionTable.svelte';
	import { formatAmount, shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import AddressFacts from '#lib/ui/details/AddressFacts.svelte';
	import ExplorerLink from '#lib/ui/ExplorerLink.svelte';
	import Page from '#lib/ui/Page.svelte';
	import { here } from '#lib/view.ts';

	const PAGE = 25;
	const asked = $derived(page.url.searchParams.get('a') ?? '');
	let limit = $state(PAGE);

	// A typo in the address is no reason to give up, so it counts as an answer
	const account = latest(() => app.call('account', asked).catch(() => null), { timed: false });
	/** In the format of this site, although links may use the other one. */
	const address = $derived(account.value?.address ?? asked);
	const transactions = latest(() => app.call('transactions', asked, limit).catch(() => []), { timed: false });
</script>

<Page title={t().address.title} back={here('/explore')} wide>
	{#if account.value}
		<div class="columns keep">
			<Panel>
				<div class="top">
					<div class="address">
						<AddressText {address} />
						<CopyButton text={address} label={shortAddress(address)} bare />
					</div>
					<div>
						<p class="muted">{t().home.balance}</p>
						<p class="balance numeric">{formatAmount(account.value.balance)} <small>KISI</small></p>
					</div>
					<div><ExplorerLink path="/address/{address}" /></div>
				</div>
			</Panel>
			<Panel title={t().transaction.details}><Facts><AddressFacts account={account.value} short /></Facts></Panel>
		</div>
		<Panel title={t().explore.latestTransactions}>
			{#if transactions.value?.length}
				<TransactionTable transactions={transactions.value} />
				{#if transactions.value.length === limit}
					<button class="button quiet fit small more" type="button" onclick={() => (limit += PAGE)}>
						{t().explore.more}
					</button>
				{:else}
					<p class="small muted more">{t().explore.onlyRecent}</p>
				{/if}
			{:else if transactions.value}
				<p class="small muted">{t().address.none}</p>
			{/if}
		</Panel>
	{:else if account.value === null}
		<p class="muted">{t().errors.address_invalid}</p>
	{/if}
</Page>

<style>
	.top {
		display: flex;
		flex-direction: column;
		gap: 16px;
	}

	.address {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
	}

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

	.more {
		margin-top: 14px;
	}
</style>
