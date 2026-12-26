<script lang="ts">
	import { addContact } from '#lib/contacts.ts';
	import { t } from '#lib/i18n/index.svelte.ts';

	let { onadded }: { onadded?: () => void } = $props();

	let name = $state('');
	let address = $state('');
	let failure = $state('');

	async function add(event: SubmitEvent) {
		event.preventDefault();
		try {
			await addContact(name, address);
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
		/>
		{#if failure}<p class="error" role="alert">{failure}</p>{/if}
	</div>
	<button class="button">{t().contacts.save}</button>
</form>
