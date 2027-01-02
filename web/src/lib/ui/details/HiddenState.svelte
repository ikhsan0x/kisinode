<script lang="ts">
	/** What the page of a transaction says while the node of this browser does not know it. */
	import { app } from '#lib/app.svelte.ts';
	import { isOver } from '#lib/hidden.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import Note from '#lib/ui/Note.svelte';

	let { id }: { id: string } = $props();

	const own = $derived(settings.stored.hidden.find((tx) => tx.id === id));
	const minutes = $derived(own ? Math.max(1, Math.ceil((own.until - app.now) / 60)) : 0);
</script>

{#if !own}
	<p class="muted">{t().transaction.notFound}</p>
{:else if isOver(own, app.now)}
	<Note>{t().hidden.over}</Note>
{:else}
	<Note icon="lock">{t().hidden.waiting(minutes)}</Note>
{/if}
