<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { saveWallet } from '#lib/backup.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { passkeysSupported } from '#lib/passkey.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import WalletDialogs, { type WalletDialog } from '#lib/ui/WalletDialogs.svelte';
	import { here } from '#lib/view.ts';
	import Line from '../Line.svelte';
	import Panel from '../Panel.svelte';
	import { pick } from '../texts/index.ts';
	import * as texts from '../texts/security.ts';

	const text = $derived(pick(texts));
	let dialog = $state<WalletDialog>();
	let changed = $state(false);
	let passkeys = $state(false);

	void passkeysSupported().then((supported) => (passkeys = supported));

	const inPasskey = $derived(!!app.passkey?.holdsWallet);
	const wordsNote = $derived(
		inPasskey && !settings.stored.wordsSeen ? text.wordsUnseen : text.wordsNote
	);

	function open(next: WalletDialog) {
		dialog = next;
		changed = false;
	}
</script>

{#snippet button(label: string, onclick: () => void, danger = false)}
	<button class={['button fit small', danger ? 'danger' : 'quiet']} type="button" {onclick}>{label}</button>
{/snippet}

<Panel title={text.wallet} flex="1 1 420px">
	{#if app.passkey}
		<Line
			icon="fingerprint"
			title={t().passkey.active}
			note={inPasskey ? t().passkey.inCloud : t().passkey.onlyHere}
		>
			{@render button(text.passkeyButton, () => open('password'))}
		</Line>
	{:else}
		<Line icon="lock" title={text.password} note={text.passwordNote}>
			{@render button(text.change, () => open('password'))}
		</Line>
		{#if passkeys}
			<Line icon="fingerprint" title={t().passkey.use} note={t().passkey.useNote}>
				{@render button(text.setUp, () => open('passkey'))}
			</Line>
		{/if}
	{/if}
	<Line icon="key" title={text.words} note={wordsNote}>
		<a class="button quiet fit small" href={here('/settings/phrase')}>{text.show}</a>
	</Line>
	<Line icon="file" title={text.file} note={text.fileNote}>
		{@render button(text.save, () => (app.passkey ? open('file') : void saveWallet()))}
	</Line>
	<Line
		icon="trash"
		title={text.remove}
		note={inPasskey ? t().passkey.removeNote : t().security.removeNote}
	>
		{@render button(text.removeButton, () => open('remove'), true)}
	</Line>
	<p role="status">{changed ? t().security.changed : ''}</p>
	<p class="muted small leak">{t().security.leak}</p>
</Panel>

<WalletDialogs bind:dialog onchanged={() => (changed = true)} />

<style>
	[role='status'] {
		color: var(--accent);
	}

	.leak {
		margin-top: 10px;
	}
</style>
