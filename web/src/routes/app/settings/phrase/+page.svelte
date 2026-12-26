<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Key } from '#lib/node/types.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { here, isDesktop } from '#lib/view.ts';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Unlock from '#lib/ui/Unlock.svelte';
	import WordList from '#lib/ui/WordList.svelte';

	const SHOWN_MS = 60_000;

	let words = $state<string[]>([]);

	$effect(() => {
		if (words.length === 0) return;
		const timer = setTimeout(() => (words = []), SHOWN_MS);
		return () => clearTimeout(timer);
	});

	async function reveal(key: Key) {
		words = (await app.call('revealPhrase', key)).split(' ');
		settings.set({ wordsSeen: true });
	}
</script>

<!-- On a computer, only the page Security leads here -->
<Page title={t().words.title} back={here(isDesktop() ? '/settings/security' : '/settings')}>
	<p class="muted">{t().words.text}</p>
	<WordList {words} covered={words.length === 0} />
	{#if words.length === 0}
		<Unlock submit={t().words.reveal} working={t().common.loading} onunlock={reveal} />
	{:else}
		<button class="button quiet" type="button" onclick={() => (words = [])}>{t().words.hide}</button>
		<Note icon="lock">{t().words.note}</Note>
	{/if}
</Page>
