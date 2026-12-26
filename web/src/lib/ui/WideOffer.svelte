<script lang="ts">
	/** Leads people with a large screen to the other website, or asks them once. */
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { WIDE, other } from '#lib/view.ts';

	const wide = matchMedia(WIDE).matches;
	const asks = $derived(wide && app.phase === 'ready' && settings.stored.view === undefined);

	if (wide && settings.stored.view === 'desktop') void goto(other(page.url), { replaceState: true });

	async function open() {
		settings.set({ view: 'desktop' });
		await goto(other(page.url));
	}
</script>

{#if asks}
	<aside class="card">
		<p>{t().wide.text}</p>
		<button class="button" type="button" onclick={open}>{t().wide.open}</button>
		<button class="button quiet" type="button" onclick={() => settings.set({ view: 'mobile' })}>
			{t().wide.stay}
		</button>
	</aside>
{/if}

<style>
	aside {
		position: fixed;
		z-index: 3;
		right: 24px;
		bottom: 24px;
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 10px;
		width: 320px;
		border: 1px solid var(--line);
	}

	p {
		grid-column: 1 / -1;
	}

	.button {
		min-height: 42px;
		font-size: 15px;
	}
</style>
