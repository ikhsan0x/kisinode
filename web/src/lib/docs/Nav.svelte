<script lang="ts">
	/** The menu of all pages: beside the text on computers, in the menu of the header on phones. */
	import { source } from '../source.ts';
	import type { SettingsLanguage } from '../settings.svelte';
	import { docsPath } from './paths.ts';
	import { docs } from './texts.ts';

	let {
		language,
		menu,
		current
	}: {
		language: SettingsLanguage;
		menu: { slug: string; group: 'guides' | 'specs' | 'kips'; title: string }[];
		current: string;
	} = $props();
	const texts = $derived(docs[language]);
	const of = (group: string) => menu.filter((entry) => entry.group === group);
</script>

{#snippet list(group: string)}
	<ul>
		{#each of(group) as { slug, title } (slug)}
			<li>
				<a href={docsPath(language, slug)} aria-current={slug === current ? 'page' : undefined}>{title}</a>
			</li>
		{/each}
	</ul>
{/snippet}

<nav aria-label={texts.name}>
	<p>{texts.groups.guides}</p>
	{@render list('guides')}
	<p>{texts.groups.specs}</p>
	{@render list('specs')}
	<!-- A long list, so it stays closed while reading something else -->
	<details open={current.startsWith('kips')}>
		<summary>{texts.groups.kips}</summary>
		{@render list('kips')}
	</details>
	<a class="plan" href={source('docs/PLAN.md')}>{texts.plan}</a>
</nav>

<style>
	nav {
		display: grid;
		gap: 4px;
		font-size: 15px;
		line-height: 1.35;
	}

	p,
	summary {
		margin-top: 16px;
		padding: 0 10px;
		font-weight: 700;
	}

	p:first-child {
		margin-top: 0;
	}

	summary {
		min-height: 36px;
		padding-block: 8px;
		cursor: pointer;
	}

	a {
		display: flex;
		align-items: center;
		min-height: 36px;
		padding: 6px 10px;
		border-radius: 8px;
		color: var(--muted);
		text-decoration: none;
	}

	a:hover {
		color: var(--text);
		background: var(--cell);
	}

	[aria-current] {
		background: var(--cell);
		color: var(--text);
		font-weight: 600;
	}

	.plan {
		margin-top: 16px;
	}

	/* Easier to hit with a finger */
	@media (pointer: coarse) {
		a {
			min-height: 44px;
		}
	}
</style>
