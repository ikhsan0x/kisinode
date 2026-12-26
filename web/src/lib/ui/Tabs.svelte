<script lang="ts">
	import { t } from '#lib/i18n/index.svelte.ts';
	import { here } from '#lib/view.ts';
	import Icon from './Icon.svelte';

	let { active }: { active: 'home' | 'map' | 'node' | 'explore' } = $props();

	const tabs = [
		{ id: 'home', href: here(''), icon: 'home' },
		{ id: 'map', href: here('/map'), icon: 'pin' },
		{ id: 'node', href: here('/node'), icon: 'node' },
		{ id: 'explore', href: here('/explore'), icon: 'search' }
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
		display: flex;
		padding: 0 8px env(safe-area-inset-bottom);
		border-top: 1px solid var(--line);
		background: var(--panel);
	}

	a {
		flex: 1;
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
