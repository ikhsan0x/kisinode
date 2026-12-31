<script lang="ts">
	/** Around every page of the documentation: header, menu, search and footer. */
	import { onMount, type Snippet } from 'svelte';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import logo from '../assets/logo.svg';
	import Bar from '../landing/Bar.svelte';
	import { wallet } from '../landing/wallet.svelte.ts';
	import { settings, type SettingsLanguage } from '../settings.svelte.ts';
	import { SOURCE } from '../source.ts';
	import Icon from '../ui/Icon.svelte';
	import Nav from './Nav.svelte';
	import { docsPath } from './paths.ts';
	import Search from './Search.svelte';
	import { docs } from './texts.ts';

	let {
		language,
		menu,
		children
	}: {
		language: SettingsLanguage;
		menu: { slug: string; group: 'guides' | 'specs' | 'kips'; title: string }[];
		children: Snippet;
	} = $props();
	const texts = $derived(docs[language]);
	const home = $derived(language === 'id' ? resolve('/id') : resolve('/'));
	const slug = $derived(page.url.pathname.replace(/^(\/id)?\/docs\/?/, ''));
	let finder = $state<Search>();

	onMount(() => {
		settings.applyTheme();
		wallet.choose();
		document.documentElement.lang = language;
	});
</script>

{#snippet tools()}
	<button type="button" class="find" aria-keyshortcuts="/ Control+K" onclick={() => finder?.open()}>
		<Icon name="search" size={20} /><span>{texts.search.open}</span><kbd aria-hidden="true">/</kbd>
	</button>
{/snippet}

{#snippet drawer()}
	<div class="drawer"><Nav {language} {menu} current={slug} /></div>
{/snippet}

<div class="landing docs">
	<a class="skip" href="#content">{texts.skip}</a>
	<Bar
		texts={texts.bar}
		{language}
		pages={{ en: docsPath('en', slug), id: docsPath('id', slug) }}
		{home}
		{tools}
		{drawer}
	/>
	<div class="frame">
		<aside><Nav {language} {menu} current={slug} /></aside>
		<main id="content">{@render children()}</main>
	</div>
	<footer>
		<img src={logo} alt="" width="40" height="40" loading="lazy" />
		<ul>
			<li><a href={home}>{texts.footer.home}</a></li>
			<li><a href="https://faucet.kevincode.space?l={language}">{texts.footer.faucet}</a></li>
			<li><a href={SOURCE}>{texts.footer.code}</a></li>
		</ul>
	</footer>
</div>

<Search bind:this={finder} {language} />

<style>
	:global(html) {
		scroll-padding-top: 84px;
	}

	.docs {
		font-size: 17px;
		line-height: 1.65;
	}

	.skip {
		position: fixed;
		z-index: 20;
		top: -80px;
		left: 16px;
		padding: 12px 18px;
		border-radius: 10px;
		background: var(--fill);
		color: var(--on-fill);
	}

	.skip:focus {
		top: 12px;
	}

	.find {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 8px;
		min-width: 44px;
		height: 44px;
		padding: 0 12px;
		border-radius: 10px;
		background: var(--cell);
		font-size: 15px;
	}

	kbd {
		padding: 0 7px;
		border: 1px solid var(--edge);
		border-radius: 5px;
		color: var(--muted);
		font: 13px/1.5 var(--mono);
	}

	.drawer {
		margin-top: 8px;
		padding-top: 12px;
		border-top: 1px solid var(--line);
	}

	.frame {
		max-width: 1240px;
		min-height: 80vh;
		margin: 0 auto;
		padding: 92px 20px 0;
	}

	aside {
		display: none;
	}

	main {
		min-width: 0;
	}

	footer {
		display: grid;
		justify-items: center;
		gap: 16px;
		margin-top: 64px;
		/* Room for the button that leads to the top */
		padding: 32px 20px 88px;
		border-top: 1px solid var(--line);
		font-size: 15px;
	}

	footer ul {
		display: flex;
		flex-wrap: wrap;
		justify-content: center;
	}

	footer a {
		display: flex;
		align-items: center;
		min-height: 44px;
		padding: 0 14px;
		color: var(--muted);
	}

	@media (max-width: 700px) {
		.find span,
		kbd {
			display: none;
		}

		.find {
			padding: 0;
			background: none;
		}
	}

	/* The logo alone, so that all buttons fit on the smallest phones */
	@media (max-width: 420px) {
		.docs :global(.brand) {
			gap: 0;
			font-size: 0;
		}
	}

	@media (min-width: 900px) {
		.frame {
			display: grid;
			grid-template-columns: 240px minmax(0, 1fr);
			gap: 40px;
		}

		aside {
			position: sticky;
			top: 76px;
			display: block;
			align-self: start;
			max-height: calc(100dvh - 84px);
			padding: 16px 4px 32px 0;
			overflow-y: auto;
			overscroll-behavior: contain;
		}

		main {
			padding-top: 8px;
		}
	}
</style>
