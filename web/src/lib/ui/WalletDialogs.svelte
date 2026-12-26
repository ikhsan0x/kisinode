<script lang="ts" module>
	export type WalletDialog = 'password' | 'passkey' | 'file' | 'remove';
</script>

<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { askPasskey, saveWallet } from '#lib/backup.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Key } from '#lib/node/types.ts';
	import Dialog from './Dialog.svelte';
	import NewPassword from './NewPassword.svelte';
	import PasskeySetup from './PasskeySetup.svelte';
	import Unlock from './Unlock.svelte';

	/** Changes what opens the wallet, saves it, or deletes it. */
	interface Props {
		/** What is open now. */
		dialog: WalletDialog | undefined;
		/** The wallet has a new password. */
		onchanged: () => void;
	}

	let { dialog = $bindable(), onchanged }: Props = $props();

	/** What opens the wallet now. Known once the user has confirmed it. */
	let old = $state.raw<Key>();
	let confirmation = $state('');

	const passwordTitle = $derived(
		app.passkey ? t().passkey.backToPassword : t().security.password
	);

	$effect(() => {
		if (!dialog) old = undefined;
	});

	async function save(password: string) {
		await saveWallet(password);
		dialog = undefined;
	}

	/** Finds typing mistakes before a passkey is created for nothing. */
	async function confirmOld(key: Key) {
		await app.call('revealPhrase', key);
		old = key;
	}

	async function change(password: string) {
		await app.changePassword(app.passkey ? await askPasskey() : old!, password);
		dialog = undefined;
		onchanged();
	}
</script>

{#if dialog === 'password'}
	<Dialog label={passwordTitle} onclose={() => (dialog = undefined)}>
		<h2 class="title">{passwordTitle}</h2>
		{#if app.passkey || old}
			<NewPassword submit={t().security.save} onsubmit={change} />
		{:else}
			<Unlock
				label={t().security.oldPassword}
				submit={t().common.next}
				working={t().common.loading}
				onunlock={confirmOld}
			/>
		{/if}
	</Dialog>
{:else if dialog === 'passkey'}
	<Dialog label={t().passkey.use} onclose={() => (dialog = undefined)}>
		<h2 class="title">{t().passkey.use}</h2>
		<p class="muted">{t().passkey.lockNote}</p>
		{#if old}
			<PasskeySetup
				kind="lock"
				submit={t().passkey.make}
				oncreated={async ({ id, secret }) => {
					const address = await app.changeToPasskey(old!, id, secret);
					dialog = undefined;
					return address;
				}}
			/>
		{:else}
			<Unlock
				label={t().security.oldPassword}
				submit={t().common.next}
				working={t().common.loading}
				onunlock={confirmOld}
			/>
		{/if}
	</Dialog>
{:else if dialog === 'file'}
	<Dialog label={t().security.file} onclose={() => (dialog = undefined)}>
		<h2 class="title">{t().security.file}</h2>
		<p class="muted">{t().passkey.filePassword}</p>
		<NewPassword submit={t().security.save} onsubmit={save} />
	</Dialog>
{:else if dialog === 'remove'}
	<Dialog label={t().security.removeTitle} onclose={() => (dialog = undefined)}>
		<h2 class="title">{t().security.removeTitle}</h2>
		<label class="muted" for="confirmation">
			{app.passkey?.holdsWallet ? t().passkey.removeText : t().security.removeText}
		</label>
		<input id="confirmation" class="field" autocomplete="off" bind:value={confirmation} />
		<button
			class="button danger"
			type="button"
			disabled={confirmation.trim() !== t().security.removeWord}
			onclick={() => app.deleteWallet()}>{t().security.remove}</button
		>
		<button class="button quiet" type="button" onclick={() => (dialog = undefined)}>
			{t().common.cancel}
		</button>
	</Dialog>
{/if}
