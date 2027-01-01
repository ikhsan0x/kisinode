<script lang="ts">
	import { goto } from '$app/navigation';
	import { abiFor, TOKEN } from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import { shortAddress } from '#lib/format.ts';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import { cleanText } from '#lib/kit/contracts.ts';
	import { kisiscan } from '#lib/kisiscan.svelte.ts';
	import type { AccountView } from '#lib/node/types.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { SYSTEM_NAMES } from '#lib/system.ts';
	import AbiForm from '#lib/ui/AbiForm.svelte';
	import Dialog from '#lib/ui/Dialog.svelte';
	import { here } from '#lib/view.ts';
	import * as texts from '../texts/contracts.ts';
	import { pick } from '../texts/index.ts';

	/** Remembers a contract of anybody, with a name. */
	let { onclose }: { onclose: () => void } = $props();

	const text = $derived(pick(texts));
	const id = $props.id();
	let query = $state('');
	let typedName = $state('');
	let failure = $state('');
	/** Set if nobody else can tell what this contract does. */
	let unknown = $state.raw<AccountView>();

	const nameFor = ({ address }: AccountView) =>
		typedName.trim() || settings.nameOf(address) || shortAddress(address);

	/** Whether the name is that of somebody else, whose payments would look the same. */
	const isTaken = (address: string) => {
		const { contacts, shared, contracts } = settings.stored;
		const system = Object.entries(SYSTEM_NAMES).map(([address, name]) => ({ address, name }));
		const wanted = typedName.trim().toLowerCase();
		return [...contacts, ...shared, ...contracts, ...system].some(
			(known) => known.address !== address && known.name.toLowerCase() === wanted
		);
	};

	async function add(event: SubmitEvent) {
		event.preventDefault();
		failure = '';
		try {
			const account = await app.call('account', query.trim());
			if (account.codeBytes === null) {
				failure = t().contracts.none;
				return;
			}
			const { address } = account;
			const suggested = cleanText(account.token?.name ?? '', 40);
			if (!typedName.trim() && !settings.nameOf(address) && suggested) {
				// Anybody can call a token like something else, so the user has to agree
				typedName = suggested;
				failure = text.nameFromChain;
				return;
			}
			if (isTaken(address)) {
				failure = t().contacts.exists;
				return;
			}
			await kisiscan.ask(address);
			const abi = abiFor(address) ?? (account.token ? TOKEN.abi : undefined);
			if (!abi) {
				unknown = account;
				return;
			}
			settings.saveContract({ address, name: nameFor(account), abi });
			await open(address);
		} catch (error) {
			failure = explain((error as Error).message);
		}
	}

	async function open(address: string) {
		onclose();
		await goto(`${here('/contracts/use')}?a=${address}`);
	}
</script>

<Dialog label={text.addByAddress} {onclose}>
	<h2 class="title">{text.addByAddress}</h2>
	{#if unknown}
		<AbiForm
			address={unknown.address}
			name={nameFor(unknown)}
			typed={typedName}
			onsaved={() => open(unknown!.address)}
		/>
	{:else}
		<form class="stack" onsubmit={add}>
			<div>
				<label class="label" for="{id}-address">{text.address}</label>
				<input
					id="{id}-address"
					class="field"
					autocomplete="off"
					autocapitalize="off"
					spellcheck="false"
					placeholder={t().contracts.addressPlaceholder}
					required
					bind:value={query}
				/>
			</div>
			<div>
				<label class="label" for="{id}-name">{t().contracts.name}</label>
				<input id="{id}-name" class="field" autocomplete="off" maxlength="40" bind:value={typedName} />
			</div>
			<p class="small muted">{text.addNote}</p>
			{#if failure}<p class="error" role="alert">{failure}</p>{/if}
			<button class="button">{text.add}</button>
		</form>
	{/if}
</Dialog>

<style>
	h2 {
		font-size: 20px;
	}
</style>
