<script lang="ts">
	/** Remembers a shared wallet with a name that only this device knows. */
	import { readAddress } from '#lib/contacts.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { rememberWallet } from '#lib/kit/own.svelte.ts';
	import { walletAt } from '#lib/kit/shared.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import * as texts from '#lib/kit/texts/shared.ts';
	import Dialog from '#lib/ui/Dialog.svelte';

	interface Props {
		/** One that is known already and only gets a name. */
		address?: string;
		onclose: () => void;
	}

	let { address, onclose }: Props = $props();

	const MAX_NAME = 40;
	const text = $derived(pick(texts).list);
	const title = $derived(address ? pick(common).name.private : text.add);
	let typed = $state('');
	let name = $state('');
	let problem = $state('');
	let busy = $state(false);

	async function add(event: SubmitEvent) {
		event.preventDefault();
		if (busy) return;
		busy = true;
		problem = '';
		try {
			const wanted = address ?? (await readAddress(typed)).address;
			if (await walletAt(wanted).catch(() => null)) {
				rememberWallet(wanted, name);
				onclose();
			} else {
				problem = text.notReal;
			}
		} catch (error) {
			problem = (error as Error).message;
		} finally {
			busy = false;
		}
	}
</script>

<Dialog label={title} {onclose}>
	<h2 class="title">{title}</h2>
	<form class="stack" onsubmit={add}>
		{#if !address}
			<div>
				<label class="label" for="shared-address">{text.address}</label>
				<input
					id="shared-address"
					class="field mono"
					autocomplete="off"
					autocapitalize="off"
					spellcheck="false"
					placeholder="kisi…"
					required
					bind:value={typed}
				/>
			</div>
		{/if}
		{#if problem}<p class="small error" role="alert">{problem}</p>{/if}
		<div>
			<label class="label" for="shared-name">{pick(common).name.private}</label>
			<input
				id="shared-name"
				class="field"
				autocomplete="off"
				maxlength={MAX_NAME}
				placeholder="Kas XI RPL 1"
				required={!!address}
				bind:value={name}
			/>
		</div>
		<button class="button" disabled={busy || (!address && !typed.trim())}>{text.addNow}</button>
	</form>
</Dialog>

<style>
	h2 {
		font-size: 20px;
	}
</style>
