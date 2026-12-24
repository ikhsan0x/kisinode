<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import type { Key } from '#lib/node/types.ts';
	import { usePasskey } from '#lib/passkey.ts';
	import Icon from './Icon.svelte';

	interface Props {
		submit: string;
		/** Replaces the text of the button while `onunlock` runs. */
		working: string;
		/** Replaces the label of the field. */
		label?: string;
		/** Gets the password, or the secret of the passkey. */
		onunlock: (key: Key) => Promise<void>;
	}

	let { submit, working, label, onunlock }: Props = $props();

	let password = $state('');
	let busy = $state(false);
	let failure = $state('');

	async function unlock(event: SubmitEvent) {
		event.preventDefault();
		if (busy) return;
		busy = true;
		failure = '';
		try {
			// Nothing may come before the passkey, or Safari forgets the click
			await onunlock(app.passkey ? (await usePasskey(app.passkey.id)).secret : password);
		} catch (error) {
			failure = explain((error as Error).message);
		} finally {
			busy = false;
			password = '';
		}
	}
</script>

<form class="stack" onsubmit={unlock}>
	{#if !app.passkey}
		<div>
			<label class="label" for="password">{label ?? t().common.password}</label>
			<input
				id="password"
				class="field"
				type="password"
				autocomplete="current-password"
				required
				bind:value={password}
			/>
		</div>
	{/if}
	{#if failure}<p class="error" role="alert">{failure}</p>{/if}
	<button class="button" disabled={busy || (!app.passkey && !password)}>
		{#if app.passkey}<Icon name="fingerprint" />{/if}
		{busy ? working : submit}
	</button>
</form>
