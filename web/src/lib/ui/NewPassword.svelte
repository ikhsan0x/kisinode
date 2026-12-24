<script lang="ts">
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import Switch from './Switch.svelte';

	/** Must match MIN_PASSWORD_CHARS in core/src/wallet/vault.rs. */
	const MIN_LENGTH = 8;

	let { submit, onsubmit }: { submit: string; onsubmit: (password: string) => Promise<void> } =
		$props();

	let first = $state('');
	let second = $state('');
	let visible = $state(false);
	let working = $state(false);
	let failure = $state('');

	const long = $derived([...first].length >= MIN_LENGTH);
	const same = $derived(first === second);
	const type = $derived(visible ? 'text' : 'password');

	async function save(event: SubmitEvent) {
		event.preventDefault();
		if (!long || !same) return;
		working = true;
		failure = '';
		try {
			await onsubmit(first);
		} catch (error) {
			failure = explain((error as Error).message);
		} finally {
			working = false;
		}
	}
</script>

<form onsubmit={save}>
	<div>
		<label class="label" for="new-password">{t().common.password}</label>
		<input id="new-password" class="field" {type} autocomplete="new-password" bind:value={first} />
		<p class="small muted">{t().create.minimum}</p>
	</div>
	<div>
		<label class="label" for="repeat-password">{t().create.repeat}</label>
		<input id="repeat-password" class="field" {type} autocomplete="new-password" bind:value={second} />
		<p class={['small', !(long && same) && 'error']} role="status">
			{#if first && !long}
				{t().create.tooShort}
			{:else if second}
				{same ? t().create.same : t().create.different}
			{/if}
		</p>
	</div>
	<div class="card show">
		{t().create.show}
		<Switch on={visible} label={t().create.show} onchange={(on) => (visible = on)} />
	</div>
	{#if failure}<p class="error" role="alert">{failure}</p>{/if}
	<button class="button" disabled={!long || !same || working}>
		{working ? t().create.working : submit}
	</button>
</form>

<style>
	form {
		flex: 1;
		display: flex;
		flex-direction: column;
		gap: 14px;
	}

	.show {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding-block: 6px;
	}

	.button {
		margin-top: auto;
	}

	[role='status'] {
		min-height: 1.4em;
	}
</style>
