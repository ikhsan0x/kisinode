<script lang="ts">
	import { resolve } from '$app/paths';
	import { t } from '#lib/i18n/index.svelte.ts';
	import Icon from './Icon.svelte';

	let { active }: { active: 'home' | 'map' | 'node' | 'explore' } = $props();

	const tabs = [
		{ id: 'home', href: resolve('/app'), icon: 'home' },
		{ id: 'map', href: resolve('/app/peta'), icon: 'pin' },
		{ id: 'node', href: resolve('/app/node'), icon: 'node' },
		{ id: 'explore', href: resolve('/app/jelajah'), icon: 'search' }
	] as const;
</script>

<nav aria-label="Kisinode">
	{#each tabs as { id, href, icon } (id)}
		<a {href} aria-current={id === active ? 'page' : undefined}>
			<Icon name={icon} size={22} />
			{t().tabs[id]}
		</a>
	{/each}
</nav>

<style>
	nav {
		position: sticky;
		bottom: 0;
		display: flex;
		justify-content: center;
		padding: 0 8px env(safe-area-inset-bottom);
		border-top: 1px solid var(--line);
		background: var(--panel);
	}

	a {
		flex: 1;
		max-width: 120px;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 2px;
		min-height: 58px;
		color: var(--muted);
		font-size: 13px;
		font-weight: 500;
		text-decoration: none;
		-webkit-tap-highlight-color: transparent;
	}

	[aria-current] {
		color: var(--accent);
		font-weight: 600;
	}
</style>
