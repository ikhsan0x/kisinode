<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import {
		abiFor,
		functionsOf,
		isRead,
		readAbi,
		selectorOf,
		signatureOf,
		TOKEN
	} from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, formatInteger, shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { kisiscan } from '#lib/kisiscan.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import ContractFunction from '#lib/ui/ContractFunction.svelte';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import ExplorerLink from '#lib/ui/ExplorerLink.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';

	const address = $derived(page.url.searchParams.get('a') ?? '');
	const account = latest(() => app.call('account', address).catch(() => null), { timed: false });
	/** Its creator sees it before the block is there. */
	const arriving = $derived(app.history.some(({ height }) => height === null));

	$effect(() => void kisiscan.ask(address));
	const saved = $derived(settings.stored.contracts.some((contract) => contract.address === address));
	/** A function that KisiScan or another site has filled in already. */
	const wanted = $derived(page.url.searchParams.get('f'));
	const filled = $derived.by(() => {
		try {
			const values: unknown = JSON.parse(page.url.searchParams.get('v') ?? '[]');
			return Array.isArray(values) ? values.map(String) : [];
		} catch {
			return [];
		}
	});

	/** What the user told, the verified source code, or how all tokens work. */
	const abi = $derived(abiFor(address) ?? (account.value?.token ? TOKEN.abi : undefined));
	const groups = $derived.by(() => {
		const functions = functionsOf(abi ?? []);
		return [
			{ title: t().contracts.reads, items: functions.filter(isRead) },
			{ title: t().contracts.writes, items: functions.filter((item) => !isRead(item)) }
		].filter(({ items }) => items.length > 0);
	});
	const name = $derived(settings.nameOf(address) ?? account.value?.token?.name);

	let editing = $state(false);
	let text = $state('');
	let typedName = $state('');
	let failure = $state('');

	function save(event: SubmitEvent) {
		event.preventDefault();
		const abi = readAbi(text);
		if (!abi) {
			failure = t().contracts.badAbi;
			return;
		}
		settings.saveContract({ address, name: typedName.trim() || name || shortAddress(address), abi });
		editing = false;
	}
</script>

<Page title={name ?? t().contracts.contract} back={resolve('/app/contracts')}>
	{#if account.value === null}
		<p class="muted">{t().errors.address_invalid}</p>
	{:else if account.value && account.value.codeBytes === null}
		<Note>{arriving ? t().contracts.arriving : t().contracts.none}</Note>
	{:else if account.value}
		<Group>
			<Fact label={t().address.title}>
				<CopyButton text={address} label={shortAddress(address)} />
			</Fact>
			<Fact label={t().address.hex}>
				<CopyButton text={account.value.hex} label={shortAddress(account.value.hex)} />
			</Fact>
			<Fact label={t().home.balance}>{formatAmount(account.value.balance)} KISI</Fact>
			<Fact label={t().contracts.codeSize}>
				{t().transaction.bytes(formatInteger(account.value.codeBytes ?? 0))}
			</Fact>
		</Group>
		{#each groups as { title, items } (title)}
			<Group {title}>
				{#each items as item (signatureOf(item))}
					{const isWanted = $derived(selectorOf(item) === wanted)}
					<ContractFunction {address} {item} abi={abi!} filled={isWanted ? filled : undefined} />
				{/each}
			</Group>
		{/each}
		{#if !abi || editing}
			<form class="stack" onsubmit={save}>
				<p class="muted">{t().contracts.needsAbi}</p>
				<div>
					<label class="label" for="name">{t().contracts.name}</label>
					<input id="name" class="field" autocomplete="off" maxlength="40" bind:value={typedName} />
				</div>
				<div>
					<label class="label" for="abi">{t().contracts.abi}</label>
					<textarea id="abi" class="field mono" rows="5" spellcheck="false" bind:value={text}
					></textarea>
					<p class="small muted">{t().contracts.abiNote}</p>
				</div>
				{#if failure}<p class="error" role="alert">{failure}</p>{/if}
				<button class="button" disabled={!text.trim()}>{t().contacts.save}</button>
			</form>
		{:else}
			<button class="button quiet" type="button" onclick={() => (editing = true)}>
				{t().contracts.changeAbi}
			</button>
			<Note>{!saved && kisiscan.abiOf(address) ? t().contracts.verified : t().contracts.trust}</Note>
			<ExplorerLink path="/address/{address}" />
		{/if}
	{/if}
</Page>

<style>
	textarea {
		padding-block: 11px;
		resize: vertical;
		font-size: 16px;
	}

	.small {
		margin-top: 6px;
	}
</style>
