<script lang="ts">
	import { addContact, readAddress } from '#lib/contacts.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { isName } from '#lib/names.ts';
	import AddressText from './AddressText.svelte';

	let { onadded }: { onadded?: () => void } = $props();

	let name = $state('');
	let address = $state('');
	let failure = $state('');
	/** Where a typed name leads. Its address is what gets saved. */
	let found = $state.raw<{ typed: string; address: string }>();

	const shown = $derived(found?.typed === address ? found : undefined);

	async function look() {
		failure = '';
		if (!isName(address)) return;
		const typed = address;
		try {
			found = { typed, address: (await readAddress(typed)).address };
		} catch (error) {
			failure = (error as Error).message;
		}
	}

	async function add(event: SubmitEvent) {
		event.preventDefault();
		// Nothing is saved before its address was on the screen
		if (isName(address) && !shown) return look();
		try {
			await addContact(name, shown?.address ?? address);
		} catch (error) {
			failure = (error as Error).message;
			return;
		}
		name = address = failure = '';
		onadded?.();
	}
</script>

<form class="stack" onsubmit={add}>
	<div>
		<label class="label" for="name">{t().contacts.name}</label>
		<input
			id="name"
			class="field"
			maxlength="40"
			required
			pattern=".*\S.*"
			autocomplete="off"
			bind:value={name}
		/>
	</div>
	<div>
		<label class="label" for="address">{t().contacts.address}</label>
		<input
			id="address"
			class="field"
			required
			autocomplete="off"
			autocapitalize="off"
			spellcheck="false"
			placeholder="kisi…"
			bind:value={address}
			onchange={look}
		/>
		{#if shown}<AddressText address={shown.address} />{/if}
		{#if failure}<p class="error" role="alert">{failure}</p>{/if}
	</div>
	<button class="button">{t().contacts.save}</button>
</form>
