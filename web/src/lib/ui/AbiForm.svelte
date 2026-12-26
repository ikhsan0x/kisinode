<script lang="ts">
	import { readAbi } from '#lib/abi.ts';
	import { shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';

	/** Asks what a contract can do, because the chain does not know that. */
	interface Props {
		address: string;
		/** What it is called so far. */
		name?: string;
		/** Name that the user has typed already. */
		typed?: string;
		onsaved: () => void;
	}

	let { address, name, typed = '', onsaved }: Props = $props();

	let text = $state('');
	// Only what it starts with
	// svelte-ignore state_referenced_locally
	let typedName = $state(typed);
	let failure = $state('');

	function save(event: SubmitEvent) {
		event.preventDefault();
		const abi = readAbi(text);
		if (!abi) {
			failure = t().contracts.badAbi;
			return;
		}
		settings.saveContract({ address, name: typedName.trim() || name || shortAddress(address), abi });
		onsaved();
	}
</script>

<form class="stack" onsubmit={save}>
	<p class="muted">{t().contracts.needsAbi}</p>
	<div>
		<label class="label" for="name">{t().contracts.name}</label>
		<input id="name" class="field" autocomplete="off" maxlength="40" bind:value={typedName} />
	</div>
	<div>
		<label class="label" for="abi">{t().contracts.abi}</label>
		<textarea id="abi" class="field mono" rows="5" spellcheck="false" bind:value={text}></textarea>
		<p class="small muted">{t().contracts.abiNote}</p>
	</div>
	{#if failure}<p class="error" role="alert">{failure}</p>{/if}
	<button class="button" disabled={!text.trim()}>{t().contacts.save}</button>
</form>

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
