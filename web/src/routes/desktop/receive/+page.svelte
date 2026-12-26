<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import Facts from '#lib/desktop/Facts.svelte';
	import Panel from '#lib/desktop/Panel.svelte';
	import WalletTabs from '#lib/desktop/WalletTabs.svelte';
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as texts from '#lib/desktop/texts/wallet.ts';
	import { cleanAmount, parseAmount, paymentLink, shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import PaymentCode from '#lib/ui/PaymentCode.svelte';
	import ShareButtons from '#lib/ui/ShareButtons.svelte';

	let typed = $state('');

	const amount = $derived(parseAmount(typed));
	const link = $derived(paymentLink(app.address, amount));
</script>

<Page title={pick(texts).title} wide>
	<WalletTabs />
	<div class="columns keep">
		<PaymentCode {link} {amount} />
		<Panel title={t().receive.address}>
			<div class="stack">
				<AddressText address={app.address} />
				{#await app.call('readAddress', app.address) then { hex }}
					<Facts>
						<Fact label={t().address.hex}><CopyButton text={hex} label={shortAddress(hex)} /></Fact>
					</Facts>
				{/await}
				<div>
					<label class="label" for="amount">{t().receive.request}</label>
					<div class="amount">
						<input
							id="amount"
							class="field"
							inputmode="decimal"
							autocomplete="off"
							placeholder="0"
							value={typed}
							oninput={(event) => {
								typed = cleanAmount(event.currentTarget.value);
								event.currentTarget.value = typed;
							}}
						/>
						<span class="muted">KISI</span>
					</div>
				</div>
				<ShareButtons text={link} />
				<Note>{t().receive.note}</Note>
			</div>
		</Panel>
	</div>
</Page>

<style>
	.columns {
		--columns: minmax(280px, 2fr) minmax(0, 3fr);
		max-width: 960px;
	}

	.stack {
		gap: 18px;
	}

	.amount {
		display: flex;
		align-items: center;
		gap: 12px;
	}
</style>
