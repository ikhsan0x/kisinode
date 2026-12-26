<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { parseAmount, paymentLink, shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { here } from '#lib/view.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Row from '#lib/ui/Row.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import PaymentCode from '#lib/ui/PaymentCode.svelte';
	import ShareButtons from '#lib/ui/ShareButtons.svelte';

	let typed = $state('');

	const amount = $derived(parseAmount(typed));
	const link = $derived(paymentLink(app.address, amount));
</script>

<Page title={t().receive.title} back={here('')}>
	<PaymentCode {link} {amount} />
	<section class="card">
		<h2 class="label">{t().receive.address}</h2>
		<AddressText address={app.address} />
		{#await app.call('readAddress', app.address) then { hex }}
			<p class="hex small muted">
				{t().address.hex}
				<CopyButton text={hex} label={shortAddress(hex)} />
			</p>
		{/await}
	</section>
	<ShareButtons text={link} />
	{#if app.status?.services}
		<Group><Row icon="file" label={t().names.title} href={here('/names')} /></Group>
	{/if}
	<details class="card">
		<summary>{t().receive.request}</summary>
		<label class="label" for="amount">{t().receive.requestAmount}</label>
		<input id="amount" class="field" inputmode="decimal" autocomplete="off" bind:value={typed} />
	</details>
	<Note>{t().receive.note}</Note>
</Page>

<style>
	.hex {
		display: flex;
		align-items: center;
		justify-content: space-between;
		margin: 8px 0 -10px;
	}

	summary {
		font-weight: 500;
		cursor: pointer;
	}

	details label {
		margin-top: 12px;
	}
</style>
