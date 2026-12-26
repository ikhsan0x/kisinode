<script lang="ts">
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import ExploreTabs from '#lib/desktop/explorer/ExploreTabs.svelte';
	import ScanPanel from '#lib/desktop/explorer/ScanPanel.svelte';
	import { scanned } from '#lib/desktop/scan.svelte.ts';
	import * as texts from '#lib/desktop/texts/explorer.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { formatAmount, formatInteger, fromUnits } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { kisiscan } from '#lib/kisiscan.svelte.ts';
	import AddressLink from '#lib/ui/AddressLink.svelte';
	import Page from '#lib/ui/Page.svelte';

	/** What KisiScan puts on one page. */
	const PAGE = 25;

	const text = $derived(pick(texts));
	const number = $derived(Math.max(1, Math.floor(Number(page.url.searchParams.get('page'))) || 1));
	const found = scanned(() => kisiscan.accounts(number));
	const last = $derived(Math.max(1, Math.ceil((found.value?.total ?? 0) / PAGE)));
	const accounts = $derived(found.value?.accounts);
</script>

<Page title={text.title} wide>
	<ExploreTabs />
	<ScanPanel
		title={text.accounts}
		note={found.value ? text.count(formatInteger(found.value.total)) : undefined}
		state={accounts?.length ? 'ready' : accounts ? 'empty' : found.value === null ? 'silent' : 'loading'}
		empty={text.nothing}
		{number}
		{last}
		hasMore={number < last}
	>
		<div class="scroller">
			<table class="table">
				<thead>
					<tr>
						<th scope="col">{text.address}</th>
						<th scope="col">{t().transaction.kind}</th>
						<th scope="col" class="right">{t().explore.sent}</th>
						<th scope="col" class="right">KISI</th>
					</tr>
				</thead>
				<tbody>
					{#each accounts ?? [] as { address, balance, nonce, contract } (address)}
						<tr>
							<th scope="row"><AddressLink {address} /></th>
							<td class="muted">
								{address === app.address ? t().address.you : contract ? t().contracts.contract : '–'}
							</td>
							<!-- For a contract, the number counts something else -->
							<td class="right">{contract ? '–' : formatInteger(nonce)}</td>
							<td class="right amount">{formatAmount(fromUnits(BigInt(balance)))}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	</ScanPanel>
</Page>

<style>
	.amount {
		font-weight: 600;
		white-space: nowrap;
	}
</style>
