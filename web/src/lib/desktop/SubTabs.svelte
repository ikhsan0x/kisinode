<script lang="ts">
	import type { Snippet } from 'svelte';
	import { page } from '$app/state';

	interface Props {
		label: string;
		/** Pages that belong together. */
		tabs: { href: string; label: string }[];
		/** At the right end. */
		aside?: Snippet;
	}

	let { label, tabs, aside }: Props = $props();
</script>

<div class="bar">
	<nav aria-label={label}>
		{#each tabs as tab (tab.href)}
			<a href={tab.href} aria-current={page.url.pathname === tab.href ? 'page' : undefined}>{tab.label}</a>
		{/each}
	</nav>
	{@render aside?.()}
</div>

<style>
	.bar,
	nav {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px;
	}

	.bar {
		justify-content: space-between;
	}

	a {
		display: flex;
		align-items: center;
		min-height: 42px;
		padding: 0 16px;
		border-radius: 10px;
		color: var(--muted);
		font-weight: 500;
		text-decoration: none;
	}

	a:hover {
		color: var(--text);
	}

	[aria-current] {
		background: var(--cell);
		color: var(--text);
		font-weight: 600;
	}
</style>
