<script lang="ts">
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import Facts from '#lib/desktop/Facts.svelte';
	import Panel from '#lib/desktop/Panel.svelte';
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as texts from '#lib/desktop/texts/wallet.ts';
	import { formatAmount, fromUnits } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { tokenOrMade } from '#lib/kit/held.ts';
	import TokenOwner from '#lib/kit/ui/TokenOwner.svelte';
	import { latest } from '#lib/latest.svelte.ts';
	import AddressLink from '#lib/ui/AddressLink.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import TokenTransfer from '#lib/ui/TokenTransfer.svelte';
	import { here } from '#lib/view.ts';

	const text = $derived(pick(texts).token);
	const address = $derived(page.url.searchParams.get('a') ?? '');
	const found = latest(() => tokenOrMade(address), { timed: false });
	const token = $derived(found.value);
</script>

<Page title={token?.name ?? t().token.title} back={here('/send')} wide>
	{#if token}
		<div class="columns">
			<Panel title={text.send(token.symbol)}><TokenTransfer {token} /></Panel>
			<Panel title={text.about}>
				<Facts>
					<Fact label={t().home.balance}>
						{formatAmount(fromUnits(BigInt(token.units), token.decimals), 8)}
						{token.symbol}
					</Fact>
					<Fact label={text.symbol}>{token.symbol}</Fact>
					<Fact label={text.decimals}>{token.decimals}</Fact>
					<Fact label={t().contracts.contract}><AddressLink {address} copy /></Fact>
				</Facts>
				<a class="button quiet fit" href="{here('/contracts/use')}?a={address}">
					{t().token.contract}
				</a>
				<Note>{t().token.note}</Note>
			</Panel>
		</div>
		<div class="owner"><TokenOwner {token} /></div>
	{:else if found.value === null}
		<p class="muted">{t().token.none}</p>
	{/if}
</Page>

<style>
	.owner {
		display: flex;
		flex-direction: column;
		gap: 16px;
		max-width: 720px;
	}

	.columns {
		--columns: minmax(0, 1.4fr) minmax(300px, 1fr);
		align-items: start;
	}

	.button {
		margin: 12px 0 16px;
	}
</style>
