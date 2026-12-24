<script lang="ts">
	import type { Snippet } from 'svelte';
	import { t } from '#lib/i18n/index.svelte.ts';
	import Icon from './Icon.svelte';
	import Tabs from './Tabs.svelte';

	interface Props {
		title: string;
		/** Where the arrow leads. */
		back?: string;
		/** Highlights a tab, and shows the tab bar. */
		tab?: 'home' | 'map' | 'node' | 'explore';
		/** Replaces the title. */
		header?: Snippet;
		actions?: Snippet;
		/** Stays at the bottom. */
		footer?: Snippet;
		/** Uses the whole width of large screens. */
		wide?: boolean;
		children: Snippet;
	}

	let { title, back, tab, header, actions, footer, wide, children }: Props = $props();
</script>

<svelte:head>
	<title>{title} · Kisinode</title>
</svelte:head>

<div class={['page', { wide }]}>
	<header>
		{#if back}
			<a class="icon-button back" href={back} aria-label={t().common.back}>
				<Icon name="back" size={22} />
			</a>
		{/if}
		{#if header}{@render header()}{:else}<h1>{title}</h1>{/if}
		{#if actions}<span class="actions">{@render actions()}</span>{/if}
	</header>
	<main>{@render children()}</main>
	{#if footer}<footer>{@render footer()}</footer>{/if}
	{#if tab}<Tabs active={tab} />{/if}
</div>

<style>
	.page {
		display: flex;
		flex-direction: column;
		max-width: 480px;
		min-height: 100dvh;
		margin: 0 auto;
	}

	.wide {
		max-width: 1120px;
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

	footer {
		position: sticky;
		bottom: 0;
		display: flex;
		flex-direction: column;
		gap: 10px;
		padding: 12px 16px calc(16px + env(safe-area-inset-bottom));
		background: var(--ground);
	}
</style>
