<script lang="ts">
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import { shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Group from '#lib/ui/Group.svelte';
	import NewPassword from '#lib/ui/NewPassword.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';

	let dialog = $state<'password' | 'remove'>();
	let old = $state('');
	let confirmation = $state('');
	let changed = $state(false);

	/** The same file that the command line wallet reads. */
	async function save() {
		const vault = await app.call('exportWallet');
		const url = URL.createObjectURL(new Blob([new Uint8Array(vault)]));
		const link = document.createElement('a');
		link.href = url;
		link.download = `kisinode-${shortAddress(app.address).replace('…', '-')}.kisi`;
		link.click();
		URL.revokeObjectURL(url);
	}

	async function change(password: string) {
		await app.call('changePassword', old, password);
		dialog = undefined;
		old = '';
		changed = true;
	}
</script>

<Page title={t().security.title} back={resolve('/app/setelan')}>
	<Group title={t().security.backup}>
		<Row
			icon="eye"
			label={t().security.words}
			note={t().security.wordsNote}
			href={resolve('/app/setelan/kata')}
		/>
		<Row icon="file" label={t().security.file} note={t().security.fileNote} onclick={save} />
	</Group>
	<Group title={t().common.password}>
		<Row icon="key" label={t().security.password} onclick={() => (dialog = 'password')} />
	</Group>
	<p role="status">{changed ? t().security.changed : ''}</p>
	<Note>{t().security.leak}</Note>
	<div class="remove">
		<button class="button danger" type="button" onclick={() => (dialog = 'remove')}>
			{t().security.remove}
		</button>
		<p class="small muted">{t().security.removeNote}</p>
	</div>
</Page>

{#if dialog === 'password'}
	<Dialog label={t().security.password} onclose={() => (dialog = undefined)}>
		<h2 class="title">{t().security.password}</h2>
		<div>
			<label class="label" for="old">{t().security.oldPassword}</label>
			<input id="old" class="field" type="password" autocomplete="current-password" bind:value={old} />
		</div>
		<NewPassword submit={t().security.save} onsubmit={change} />
	</Dialog>
{:else if dialog === 'remove'}
	<Dialog label={t().security.removeTitle} onclose={() => (dialog = undefined)}>
		<h2 class="title">{t().security.removeTitle}</h2>
		<label class="muted" for="confirmation">{t().security.removeText}</label>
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
