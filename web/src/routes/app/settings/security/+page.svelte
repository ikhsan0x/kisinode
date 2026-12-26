<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { saveWallet } from '#lib/backup.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { passkeysSupported } from '#lib/passkey.ts';
	import { here } from '#lib/view.ts';
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
	import WalletDialogs, { type WalletDialog } from '#lib/ui/WalletDialogs.svelte';

	let dialog = $state<WalletDialog>();
	let changed = $state(false);
	let passkeys = $state(false);

	void passkeysSupported().then((supported) => (passkeys = supported));

	function open(next: WalletDialog) {
		dialog = next;
		changed = false;
	}
</script>

<Page title={t().security.title} back={here('/settings')}>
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
			href={here('/settings/phrase')}
		/>
		<Row
			icon="file"
			label={t().security.file}
			note={t().security.fileNote}
			onclick={() => (app.passkey ? open('file') : saveWallet())}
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

<WalletDialogs bind:dialog onchanged={() => (changed = true)} />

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
