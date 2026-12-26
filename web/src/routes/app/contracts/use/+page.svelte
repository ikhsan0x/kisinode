<script lang="ts">
	import { page } from '$app/state';
	import { selectorOf, signatureOf } from '#lib/abi.ts';
	import { contractAt, readFilled } from '#lib/contract.svelte.ts';
	import { formatAmount, formatInteger, shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { here } from '#lib/view.ts';
	import AbiForm from '#lib/ui/AbiForm.svelte';
	import ContractFunction from '#lib/ui/ContractFunction.svelte';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import ExplorerLink from '#lib/ui/ExplorerLink.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';

	const address = $derived(page.url.searchParams.get('a') ?? '');
	const contract = contractAt(() => address);
	const { account, abi, name } = $derived(contract);
	const filled = $derived(readFilled(page.url.searchParams));
	const groups = $derived(
		[
			{ title: t().contracts.reads, items: contract.reads },
			{ title: t().contracts.writes, items: contract.writes }
		].filter(({ items }) => items.length > 0)
	);

	let editing = $state(false);
</script>

<Page title={name ?? t().contracts.contract} back={here('/contracts')}>
	{#if account === null}
		<p class="muted">{t().errors.address_invalid}</p>
	{:else if account && account.codeBytes === null}
		<Note>{contract.isArriving ? t().contracts.arriving : t().contracts.none}</Note>
	{:else if account}
		<Group>
			<Fact label={t().address.title}>
				<CopyButton text={address} label={shortAddress(address)} />
			</Fact>
			<Fact label={t().address.hex}>
				<CopyButton text={account.hex} label={shortAddress(account.hex)} />
			</Fact>
			<Fact label={t().home.balance}>{formatAmount(account.balance)} KISI</Fact>
			<Fact label={t().contracts.codeSize}>
				{t().transaction.bytes(formatInteger(account.codeBytes ?? 0))}
			</Fact>
		</Group>
		{#each groups as { title, items } (title)}
			<Group {title}>
				{#each items as item (signatureOf(item))}
					{const isWanted = $derived(selectorOf(item) === filled.selector)}
					<ContractFunction {address} {item} abi={abi!} filled={isWanted ? filled.values : undefined} />
				{/each}
			</Group>
		{/each}
		{#if !abi || editing}
			<AbiForm {address} {name} onsaved={() => (editing = false)} />
		{:else}
			<button class="button quiet" type="button" onclick={() => (editing = true)}>
				{t().contracts.changeAbi}
			</button>
			<Note>{!contract.isSaved && contract.isVerified ? t().contracts.verified : t().contracts.trust}</Note>
			<ExplorerLink path="/address/{address}" />
		{/if}
	{/if}
</Page>
