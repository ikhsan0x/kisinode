<script lang="ts">
	import { page } from '$app/state';
	import { selectorOf } from '#lib/abi.ts';
	import { contractAt, readFilled } from '#lib/contract.svelte.ts';
	import { shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import AbiForm from '#lib/ui/AbiForm.svelte';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Panel from '../Panel.svelte';
	import * as texts from '../texts/contracts.ts';
	import { pick } from '../texts/index.ts';
	import ContractFacts from './ContractFacts.svelte';
	import FunctionList from './FunctionList.svelte';
	import FunctionPanel from './FunctionPanel.svelte';

	/** One contract: what it can do, one function of it, and facts about it. */
	let { address }: { address: string } = $props();

	const text = $derived(pick(texts));
	const contract = contractAt(() => address);
	const { account, abi, reads, writes } = $derived(contract);
	const filled = $derived(readFilled(page.url.searchParams));
	const name = $derived(contract.name ?? shortAddress(address));

	/** Selector of the function that the user has clicked. */
	let clicked = $state<string>();
	let editing = $state(false);
	const chosen = $derived.by(() => {
		const all = [...writes, ...reads];
		const find = (selector?: string | null) => all.find((item) => selectorOf(item) === selector);
		return find(clicked) ?? find(filled.selector) ?? all.at(0);
	});
</script>

{#if account === null}
	<Panel><p class="muted">{t().errors.address_invalid}</p></Panel>
{:else if account && account.codeBytes === null}
	<Panel><Note>{contract.isArriving ? t().contracts.arriving : t().contracts.none}</Note></Panel>
{:else if account}
	<div class="flow">
		<Panel title={text.functions} flex="1 1 230px">
			<FunctionList
				{reads}
				{writes}
				{chosen}
				onchoose={(item) => (clicked = selectorOf(item))}
			/>
		</Panel>
		<Panel flex="3 1 420px">
			{#if chosen && abi}
				{const selector = $derived(selectorOf(chosen))}
				{#key selector}
					<FunctionPanel
						{address}
						contract={name}
						item={chosen}
						{abi}
						filled={selector === filled.selector ? filled.values : []}
					/>
				{/key}
			{:else}
				<AbiForm {address} {name} onsaved={() => {}} />
			{/if}
		</Panel>
		<Panel title={text.contract} flex="1 1 260px">
			<ContractFacts {account} isVerified={contract.isVerified} onedit={() => (editing = true)} />
		</Panel>
	</div>
{/if}

{#if editing}
	<Dialog label={t().contracts.changeAbi} onclose={() => (editing = false)}>
		<h2 class="title">{t().contracts.changeAbi}</h2>
		<AbiForm {address} {name} onsaved={() => (editing = false)} />
	</Dialog>
{/if}

<style>
	h2 {
		font-size: 20px;
	}
</style>
