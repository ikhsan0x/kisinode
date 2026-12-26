<script lang="ts">
	import { page } from '$app/state';
	import ExploreTabs from '#lib/desktop/explorer/ExploreTabs.svelte';
	import ScanPanel from '#lib/desktop/explorer/ScanPanel.svelte';
	import { scanned } from '#lib/desktop/scan.svelte.ts';
	import * as texts from '#lib/desktop/texts/explorer.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { formatAmount, formatInteger, fromUnits, shortAddress } from '#lib/format.ts';
	import { kisiscan } from '#lib/kisiscan.svelte.ts';
	import Page from '#lib/ui/Page.svelte';
	import { here } from '#lib/view.ts';

	/** What KisiScan puts on one page. */
	const PAGE = 25;

	const text = $derived(pick(texts));
	const number = $derived(Math.max(1, Math.floor(Number(page.url.searchParams.get('page'))) || 1));
	const found = scanned(() => kisiscan.tokens(number));
	const tokens = $derived(found.value);
</script>

<Page title={text.title} wide>
	<ExploreTabs />
	<ScanPanel
		title={text.tokens}
		state={tokens?.length ? 'ready' : tokens ? 'empty' : tokens === null ? 'silent' : 'loading'}
		empty={text.noTokens}
		{number}
		hasMore={tokens?.length === PAGE}
	>
		<div class="scroller">
			<table class="table">
				<thead>
					<tr>
						<th scope="col">{text.name}</th>
						<th scope="col">{text.symbol}</th>
						<th scope="col">{text.contract}</th>
						<th scope="col" class="right">{text.holders}</th>
						<th scope="col" class="right">{text.transfers}</th>
						<th scope="col" class="right">{text.supply}</th>
					</tr>
				</thead>
				<tbody>
					{#each tokens ?? [] as token (token.address)}
						<tr>
							<th scope="row" class="cut" title={token.name}>{token.name}</th>
							<td class="cut" title={token.symbol}>{token.symbol}</td>
							<!-- Anybody can use any name, so the address is what counts -->
							<td><a class="mono" href="{here('/address')}?a={token.address}">{shortAddress(token.address)}</a></td>
							<td class="right">{formatInteger(token.holders)}</td>
							<td class="right">{formatInteger(token.transfers)}</td>
							<td class="right cut">{formatAmount(fromUnits(BigInt(token.supply), token.decimals))}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	</ScanPanel>
</Page>

<style>
	.cut {
		max-width: 260px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
</style>
