<script lang="ts">
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import { shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Key } from '#lib/node/types.ts';
	import { passkeysSupported, usePasskey } from '#lib/passkey.ts';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Group from '#lib/ui/Group.svelte';
	import NewPassword from '#lib/ui/NewPassword.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import PasskeySetup from '#lib/ui/PasskeySetup.svelte';
	import Row from '#lib/ui/Row.svelte';
	import Unlock from '#lib/ui/Unlock.svelte';

	let dialog = $state<'password' | 'passkey' | 'file' | 'remove'>();
	/** What opens the wallet now. Known once the user has confirmed it. */
	let old = $state.raw<Key>();
	let confirmation = $state('');
	let changed = $state(false);
	let passkeys = $state(false);

	const passwordTitle = $derived(
		app.passkey ? t().passkey.backToPassword : t().security.password
	);

	void passkeysSupported().then((supported) => (passkeys = supported));

	function open(next: typeof dialog) {
		old = undefined;
		dialog = next;
		changed = false;
	}

	/** The secret of the passkey, for actions that also need a new password. */
	const askPasskey = async () => (await usePasskey(app.passkey!.id)).secret;

	/** The same file that the command line wallet reads. */
	async function save(password?: string) {
		const fresh = password === undefined ? undefined : { key: await askPasskey(), password };
		const vault = await app.call('exportWallet', fresh);
		const url = URL.createObjectURL(new Blob([new Uint8Array(vault)]));
		const link = document.createElement('a');
		link.href = url;
		link.download = `kisinode-${shortAddress(app.address).replace('…', '-')}.kisi`;
		link.click();
		URL.revokeObjectURL(url);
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
		changed = true;
	}
</script>

<Page title={t().security.title} back={resolve('/app/settings')}>
	<Group title={t().security.lock}>
		{#if app.passkey}
			<Row
				icon="fingerprint"
				label={t().passkey.active}
				note={app.passkey.holdsWallet ? t().passkey.inCloud : t().passkey.onlyHere}
			/>
			<Row icon="key" label={t().passkey.backToPassword} onclick={() => open('password')} />
		{:else}
			{#if passkeys}
				<Row
					icon="fingerprint"
					label={t().passkey.use}
					note={t().passkey.useNote}
					onclick={() => open('passkey')}
				/>
			{/if}
			<Row icon="key" label={t().security.password} onclick={() => open('password')} />
		{/if}
	</Group>
	<p role="status">{changed ? t().security.changed : ''}</p>
	<Group title={t().security.backup}>
		<Row
			icon="eye"
			label={t().security.words}
			note={app.passkey ? t().passkey.needed : t().security.wordsNote}
			href={resolve('/app/settings/phrase')}
		/>
		<Row
			icon="file"
			label={t().security.file}
			note={t().security.fileNote}
			onclick={() => (app.passkey ? open('file') : save())}
		/>
	</Group>
	<Note>{t().security.leak}</Note>
	<div class="remove">
		<button class="button danger" type="button" onclick={() => open('remove')}>
			{t().security.remove}
		</button>
		<p class="small muted">
			{app.passkey?.holdsWallet ? t().passkey.removeNote : t().security.removeNote}
		</p>
	</div>
</Page>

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

<style>
	.remove {
		margin-top: auto;
		text-align: center;
	}

	.remove p {
		margin-top: 8px;
	}

	[role='status']:empty {
		display: none;
	}
</style>
