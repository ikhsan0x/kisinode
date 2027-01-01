<script lang="ts">
	/** Somebody from the address book, a name such as `budi.kisi`, or any address. */
	import { untrack } from 'svelte';
	import { readReceiver } from '#lib/contacts.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Receiver } from '#lib/nameService.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Scanner from '#lib/ui/Scanner.svelte';
	import * as common from '../texts/common.ts';

	interface Props {
		label: string;
		/** Who it is. Missing while the field cannot be read. */
		receiver?: Receiver;
		/** What the field says at first. */
		initial?: string;
		/** For lists: takes everybody that is found, and empties the field. Gives why
		 * somebody cannot be taken. */
		onadd?: (receiver: Receiver) => string | undefined;
		/** Addresses that are not offered. */
		without?: string[];
	}

	let { label, receiver = $bindable(), initial = '', onadd, without = [] }: Props = $props();

	const MOST_OFFERED = 6;
	const canScan = 'BarcodeDetector' in window;
	const uid = $props.id();

	let value = $state(untrack(() => initial));
	let problem = $state('');
	let scanning = $state(false);
	const offered = $derived(
		settings.stored.contacts.filter(({ address }) => !without.includes(address)).slice(0, MOST_OFFERED)
	);

	/** What was read last. Pressing Enter and leaving the field both ask for it. */
	let looked = '';

	async function read() {
		const typed = value;
		if (typed === looked && (receiver || problem)) return;
		looked = typed;
		problem = '';
		receiver = undefined;
		if (!typed.trim()) return;
		try {
			const found = await readReceiver(typed);
			// Something else was typed in the meantime
			if (typed !== value) return;
			if (!onadd) {
				receiver = found;
				return;
			}
			problem = onadd(found) ?? '';
			if (!problem) value = '';
		} catch (error) {
			if (typed === value) problem = (error as Error).message;
		}
	}

	if (untrack(() => initial)) void read();

	function use(text: string) {
		scanning = false;
		value = text;
		void read();
	}

	function pressed(event: KeyboardEvent) {
		if (event.key !== 'Enter') return;
		// It would send the whole form
		event.preventDefault();
		void read();
	}
</script>

<div>
	<label class="label" for={uid}>{label}</label>
	<div class="field around">
		<input
			id={uid}
			autocomplete="off"
			autocapitalize="off"
			spellcheck="false"
			placeholder={pick(common).name.anybody}
			aria-invalid={!!problem}
			aria-describedby="{uid}-problem"
			bind:value
			oninput={() => {
				receiver = undefined;
				problem = '';
			}}
			onchange={read}
			onkeydown={pressed}
		/>
		{#if canScan}
			<button class="icon-button" type="button" aria-label={t().send.scan} onclick={() => (scanning = true)}>
				<Icon name="scan" />
			</button>
		{/if}
	</div>
	<p id="{uid}-problem" class="small error" role="status">{problem}</p>
	{#if offered.length > 0}
		<div class="chips">
			{#each offered as { name, address } (address)}
				<button type="button" aria-pressed={receiver?.address === address} onclick={() => use(name)}>
					{#if receiver?.address === address}<Icon name="check" size={14} width={3} />{/if}{name}
				</button>
			{/each}
		</div>
	{/if}
	{#if receiver}<div class="found"><AddressText address={receiver.address} /></div>{/if}
</div>

{#if scanning}
	<Dialog label={t().scan.title} onclose={() => (scanning = false)}><Scanner onscan={use} /></Dialog>
{/if}

<style>
	.around {
		display: flex;
		align-items: center;
		padding-right: 4px;
	}

	.around:focus-within {
		outline: 2px solid var(--text);
		outline-offset: 2px;
	}

	input {
		flex: 1;
		min-width: 0;
		padding: 0;
		border: 0;
		outline: 0;
		background: none;
		text-overflow: ellipsis;
	}

	.error:not(:empty) {
		margin-top: 6px;
	}

	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
		margin-top: 8px;
	}

	.chips button {
		display: flex;
		align-items: center;
		gap: 6px;
		min-height: 38px;
		padding: 0 12px;
		border: 1px solid var(--line);
		border-radius: 9px;
		font-size: 14px;
		font-weight: 500;
	}

	.chips [aria-pressed='true'] {
		border-color: var(--accent);
	}

	.found {
		margin-top: 8px;
	}
</style>
