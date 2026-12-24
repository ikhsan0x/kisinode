<script lang="ts">
	import type { Snippet } from 'svelte';
	import { app } from '#lib/app.svelte.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import Icon from './Icon.svelte';
	import Tabs from './Tabs.svelte';

	interface Props {
		title: string;
		/** Where the arrow leads if there is no earlier page. */
		back?: string;
		/** The tab that this page belongs to. */
		tab?: 'home' | 'map' | 'node' | 'explore';
		/** Replaces the title. */
		header?: Snippet;
		actions?: Snippet;
		/** Stays at the bottom, above the tabs. */
		footer?: Snippet;
		children: Snippet;
	}

	let { title, back, tab = 'home', header, actions, footer, children }: Props = $props();

	/** People also come here from other pages than the usual one. */
	function goBack(event: MouseEvent) {
		// Not known to TypeScript yet
		const { navigation } = window as { navigation?: { canGoBack: boolean } };
		if (!navigation?.canGoBack) return;
		event.preventDefault();
		history.back();
	}
</script>

<svelte:head>
	<title>{title} · Kisinode</title>
</svelte:head>

<div class="page">
	<header>
		{#if back}
			<a class="icon-button back" href={back} aria-label={t().common.back} onclick={goBack}>
				<Icon name="back" size={22} />
			</a>
		{/if}
		{#if header}{@render header()}{:else}<h1>{title}</h1>{/if}
		{#if actions}<span class="actions">{@render actions()}</span>{/if}
	</header>
	<main>
		{#if app.outdated}
			<section class="card outdated" role="status">
				<p>{t().start.outdated}</p>
				<button class="button" type="button" onclick={() => location.reload()}>
					{t().start.reload}
				</button>
			</section>
		{/if}
		{@render children()}
	</main>
	<div class="bottom">
		{#if footer}<footer>{@render footer()}</footer>{/if}
		<!-- Without a wallet, the tabs lead nowhere -->
		{#if app.phase === 'ready'}<Tabs active={tab} />{/if}
	</div>
</div>

<style>
	.page {
		display: flex;
		flex-direction: column;
		max-width: 480px;
		min-height: 100dvh;
		margin: 0 auto;
	}

	header {
		position: sticky;
		top: 0;
		z-index: 1;
		display: flex;
		align-items: center;
		min-height: 52px;
		padding: 0 16px;
		background: var(--ground);
	}

	.outdated {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 12px;
	}

	.outdated p {
		flex: 1 1 200px;
	}

	h1 {
		font-size: 18px;
		font-weight: 600;
	}

	.back {
		margin-left: -12px;
	}

	.actions {
		display: flex;
		margin: 0 -12px 0 auto;
	}

	main {
		flex: 1;
		display: flex;
		flex-direction: column;
		gap: 14px;
		padding: 4px 16px 16px;
	}

	.bottom {
		position: sticky;
		bottom: 0;
		padding-bottom: env(safe-area-inset-bottom);
		background: var(--ground);
	}

	/* The tabs have a color of their own down to the edge */
	.bottom:has(:global(nav)) {
		padding-bottom: 0;
	}

	footer {
		display: flex;
		flex-direction: column;
		gap: 10px;
		padding: 12px 16px 16px;
	}
</style>
