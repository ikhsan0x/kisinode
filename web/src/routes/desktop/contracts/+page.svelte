<script lang="ts">
	import { page } from '$app/state';
	import { ownContracts } from '#lib/contracts.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { nameOf } from '#lib/format.ts';
	import AddContract from '#lib/desktop/contracts/AddContract.svelte';
	import { batch } from '#lib/desktop/contracts/batch.svelte.ts';
	import BatchPanel from '#lib/desktop/contracts/BatchPanel.svelte';
	import ContractIntro from '#lib/desktop/contracts/ContractIntro.svelte';
	import ContractTable from '#lib/desktop/contracts/ContractTable.svelte';
	import ContractTabs from '#lib/desktop/contracts/ContractTabs.svelte';
	import ContractView from '#lib/desktop/contracts/ContractView.svelte';
	import Panel from '#lib/desktop/Panel.svelte';
	import * as texts from '#lib/desktop/texts/contracts.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import ContractsSoon from '#lib/ui/ContractsSoon.svelte';
	import Page from '#lib/ui/Page.svelte';

	const text = $derived(pick(texts));
	const contracts = $derived(ownContracts());
	/** Without one in the address of the page, the newest one of the user. */
	const address = $derived(page.url.searchParams.get('a') ?? contracts.at(0)?.address);
	let adding = $state(false);
</script>

<Page title={text.title} wide>
	<ContractTabs>
		{#snippet aside()}
			{#if address}
				<p><span class="muted">{text.open}</span> <b>{nameOf(address)}</b></p>
			{/if}
		{/snippet}
	</ContractTabs>
	<ContractsSoon />
	{#if address}
		{#key address}<ContractView {address} />{/key}
	{:else}
		<ContractIntro onadd={() => (adding = true)} />
	{/if}
	{#if batch.calls.length > 0}<BatchPanel />{/if}
	{#if contracts.length > 0}
		<Panel title={t().contracts.yours}>
			{#snippet aside()}
				<button class="link" type="button" onclick={() => (adding = true)}>{text.addByAddress}</button>
			{/snippet}
			<ContractTable />
		</Panel>
	{/if}
</Page>

{#if adding}<AddContract onclose={() => (adding = false)} />{/if}

<style>
	b {
		font-weight: 600;
	}
</style>
