<script lang="ts">
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import WordList from '#lib/ui/WordList.svelte';

	const SHOWN_MS = 60_000;

	let password = $state('');
	let words = $state<string[]>([]);
	let failure = $state('');
	let working = $state(false);

	$effect(() => {
		if (words.length === 0) return;
		const timer = setTimeout(() => (words = []), SHOWN_MS);
		return () => clearTimeout(timer);
	});

	async function reveal(event: SubmitEvent) {
		event.preventDefault();
		working = true;
		failure = '';
		try {
			words = (await app.call('revealPhrase', password)).split(' ');
		} catch (error) {
			failure = explain((error as Error).message);
		} finally {
			working = false;
			password = '';
		}
	}
</script>

<Page title={t().words.title} back={resolve('/app/setelan')}>
	<p class="muted">{t().words.text}</p>
	<WordList {words} covered={words.length === 0} />
	{#if words.length === 0}
		<form class="stack" onsubmit={reveal}>
			<div>
				<label class="label" for="password">{t().common.password}</label>
				<input
					id="password"
					class="field"
					type="password"
					autocomplete="current-password"
					required
					bind:value={password}
				/>
				{#if failure}<p class="error" role="alert">{failure}</p>{/if}
			</div>
			<button class="button" disabled={working || !password}>
				{working ? t().common.loading : t().words.reveal}
			</button>
		</form>
	{:else}
		<button class="button quiet" type="button" onclick={() => (words = [])}>{t().words.hide}</button>
		<Note icon="lock">{t().words.note}</Note>
	{/if}
</Page>
