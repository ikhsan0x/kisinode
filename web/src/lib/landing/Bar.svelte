<script lang="ts">
	import type { Snippet } from 'svelte';
	import { afterNavigate } from '$app/navigation';
	import logo from '../assets/logo.svg';
	import { docsPath } from '../docs/paths.ts';
	import { settings, type SettingsLanguage } from '../settings.svelte.ts';
	import { wantsCalm } from './motion.ts';
	import { landing, type LandingTexts } from './texts.ts';
	import { wallet } from './wallet.svelte.ts';

	/** The header, and the way back to the top. Other pages than the landing page give their
	 * address in both languages, and where the logo leads. They have no links to sections.
	 * `tools` adds buttons, and `drawer` replaces what the menu of small screens shows. */
	interface Props {
		texts: Pick<LandingTexts, 'language' | 'theme' | 'toTop' | 'open' | 'menu'> & {
			nav?: LandingTexts['nav'];
		};
		language: SettingsLanguage;
		pages?: Record<SettingsLanguage, string>;
		home?: string;
		tools?: Snippet;
		drawer?: Snippet;
	}

	let { texts, language, pages, home, tools, drawer }: Props = $props();

	const links = $derived.by(() => {
		const { nav } = texts;
		if (!nav) return [];
		const sections = (['how', 'quantum', 'staking', 'contracts', 'questions'] as const).map(
			(id) => [`#${id}`, nav[id]] as const
		);
		return [...sections, [docsPath(language), nav.docs] as const];
	});

	let scrolled = $state(0);
	/** From 0 to 1, for the ring around the button. */
	let progress = $state(0);
	let menu = $state<HTMLDetailsElement>();

	afterNavigate(() => {
		if (menu) menu.open = false;
	});

	function follow() {
		scrolled = scrollY;
		const length = document.documentElement.scrollHeight - innerHeight;
		progress = length > 0 ? Math.min(1, scrollY / length) : 0;
	}

	async function switchTheme({ currentTarget }: MouseEvent) {
		const root = document.documentElement;
		const theme = root.dataset.theme === 'light' ? 'dark' : 'light';
		const change = () => settings.set({ theme });
		if (wantsCalm() || !document.startViewTransition) return change();
		// The new theme spreads out from the button
		const box = (currentTarget as HTMLElement).getBoundingClientRect();
		const [x, y] = [box.left + box.width / 2, box.top + box.height / 2];
		const far = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
		root.classList.add('spreading');
		const transition = document.startViewTransition(change);
		try {
			await transition.ready;
			root.animate(
				{ clipPath: [`circle(0 at ${x}px ${y}px)`, `circle(${far}px at ${x}px ${y}px)`] },
				{ duration: 480, easing: 'cubic-bezier(.4,0,.2,1)', pseudoElement: '::view-transition-new(root)' }
			);
			await transition.finished;
		} catch {
			// Another change came first
		} finally {
			root.classList.remove('spreading');
		}
	}

	/** Stays in the section that is on the screen. */
	function choose(event: MouseEvent, chosen: SettingsLanguage) {
		settings.set({ language: chosen, decimal: chosen === 'id' ? ',' : '.' });
		const sections = [...document.querySelectorAll('main section[id]')];
		const here = sections.filter((s) => s.getBoundingClientRect().top < innerHeight / 2).pop();
		if (here && here.id !== 'top') (event.currentTarget as HTMLAnchorElement).hash = here.id;
	}

	function toTop(event: MouseEvent) {
		event.preventDefault();
		scrollTo({ top: 0, behavior: wantsCalm() ? 'auto' : 'smooth' });
		history.replaceState(history.state, '', location.pathname);
	}
</script>

<svelte:window
	onscroll={follow}
	onresize={follow}
	onclick={(event) => menu && !menu.contains(event.target as Node) && (menu.open = false)}
	onkeydown={(event) => event.key === 'Escape' && menu && (menu.open = false)}
/>

{#snippet languages()}
	<span class="languages" role="group" aria-label={texts.language}>
		{#each ['en', 'id'] as const as choice (choice)}
			<a
				href={pages ? pages[choice] : landing[choice].path}
				hreflang={choice}
				lang={choice}
				aria-label={choice === 'en' ? 'English' : 'Bahasa Indonesia'}
				aria-current={choice === language ? 'page' : undefined}
				data-sveltekit-reload
				onclick={(event) => choose(event, choice)}>{choice.toUpperCase()}</a
			>
		{/each}
	</span>
{/snippet}

<header class={{ stuck: scrolled > 16, many: links.length > 0 }}>
	<div>
		<a class="brand" href={home ?? '#top'} onclick={home ? undefined : toTop}>
			<img src={logo} alt="" width="32" height="32" />Kisinode
		</a>
		<nav>
			{#each links as [href, label] (href)}<a {href}>{label}</a>{/each}
		</nav>
		{@render languages()}
		{@render tools?.()}
		<button type="button" class="round" aria-label={texts.theme} onclick={switchTheme}>
			<svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true">
				<path class="sun" d="M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2.5v2M12 19.5v2M2.500 12h2M19.500 12h2M5.300 5.300l1.400 1.400M17.300 17.300l1.400 1.400M18.700 5.300l-1.400 1.400M6.700 17.300l-1.400 1.400" />
				<path class="moon" d="M20 14A8 8 0 0 1 10 4a8 8 0 1 0 10 10z" />
			</svg>
		</button>
		<a class="press small" href={wallet.href}>{texts.open}</a>
		<details bind:this={menu}>
			<summary class="round" aria-label={texts.menu}>
				<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true"><path d="M4 8h16M4 16h16" /></svg>
			</summary>
			<div class={['menu', drawer && 'long']}>
				{#each links as [href, label] (href)}
					<a {href} onclick={() => menu && (menu.open = false)}>{label}</a>
				{/each}
				<a href={wallet.href}>{texts.open}</a>
				{@render drawer?.()}
			</div>
		</details>
	</div>
</header>

<a class={['up', scrolled > 600 && 'shown']} href="#top" aria-label={texts.toTop} onclick={toTop}>
	<svg viewBox="0 0 56 56" width="56" height="56" aria-hidden="true">
		<circle class="track" cx="28" cy="28" r="25.5" />
		<circle class="done" cx="28" cy="28" r="25.5" pathLength="1" style:stroke-dashoffset={1 - progress} />
		<path d="M28 37V20M20.500 27 28 19.500 35.500 27" />
	</svg>
</a>

<style>
	/* Also for the buttons of the page below */
	:global(.landing .press) {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		min-height: 52px;
		padding: 0 22px;
		border-radius: 12px;
		background: var(--fill);
		color: var(--on-fill);
		font-size: 17px;
		font-weight: 600;
		text-decoration: none;
		transition: transform 0.16s ease-out;
	}

	:global(.landing .press:active) {
		transform: scale(0.97);
	}

	:global(.landing .press:disabled) {
		opacity: 0.7;
	}

	:global(.landing .press.small) {
		min-height: 44px;
		padding: 0 16px;
		font-size: 15px;
	}

	:global(.landing .press.quiet) {
		background: var(--cell);
		color: var(--text);
	}

	header {
		position: fixed;
		z-index: 10;
		inset: 0 0 auto;
		transition: background-color 0.25s, box-shadow 0.25s;
	}

	.stuck {
		background: var(--ground);
		box-shadow: 0 1px 0 var(--line);
	}

	header > div {
		display: flex;
		align-items: center;
		gap: 10px;
		max-width: 1240px;
		min-height: 68px;
		margin: 0 auto;
		padding: 0 20px;
	}

	.brand {
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 44px;
		color: var(--text);
		font-size: 20px;
		font-weight: 700;
		text-decoration: none;
	}

	nav {
		display: flex;
		margin: 0 auto;
	}

	nav a {
		white-space: nowrap;
	}

	nav a,
	.menu a {
		display: flex;
		align-items: center;
		min-height: 44px;
		padding: 0 13px;
		border-radius: 10px;
		color: var(--text);
		text-decoration: none;
	}

	nav a:hover,
	.menu a:hover,
	.round:hover {
		background: var(--cell);
	}

	.languages {
		display: flex;
		margin-left: auto;
	}

	nav + .languages {
		margin-left: 0;
	}

	nav:empty + .languages {
		margin-left: auto;
	}

	.languages a {
		display: grid;
		place-items: center;
		min-width: 44px;
		min-height: 44px;
		color: var(--muted);
		text-decoration: none;
	}

	.languages [aria-current] {
		color: var(--text);
		font-weight: 700;
	}

	.round {
		display: grid;
		place-items: center;
		width: 44px;
		height: 44px;
		border-radius: 10px;
		color: var(--text);
		list-style: none;
		cursor: pointer;
	}

	.round::-webkit-details-marker {
		display: none;
	}

	path {
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	:global(:root[data-theme='light']) .sun,
	:global(:root:not([data-theme='light'])) .moon {
		display: none;
	}

	details {
		position: relative;
		display: none;
	}

	.menu {
		position: absolute;
		top: 52px;
		right: 0;
		width: 230px;
		padding: 8px;
		border-radius: 14px;
		background: var(--panel);
		box-shadow: 0 16px 48px rgb(0 0 0 / 0.35), 0 0 0 1px var(--line);
	}

	.long {
		width: min(320px, calc(100vw - 32px));
		max-height: calc(100dvh - 88px);
		overflow-y: auto;
		overscroll-behavior: contain;
	}

	.up {
		position: fixed;
		z-index: 9;
		right: max(18px, env(safe-area-inset-right));
		bottom: max(18px, env(safe-area-inset-bottom));
		border-radius: 50%;
		background: var(--panel);
		color: var(--text);
		visibility: hidden;
		opacity: 0;
		transform: translateY(16px);
		transition:
			opacity 0.25s,
			transform 0.25s,
			visibility 0.25s;
	}

	.shown {
		visibility: visible;
		opacity: 1;
		transform: none;
	}

	.up svg {
		display: block;
	}

	.up circle {
		fill: none;
		stroke-width: 3;
	}

	.track {
		stroke: var(--line);
	}

	.done {
		stroke: var(--block);
		stroke-dasharray: 1 1;
		transform: rotate(-90deg);
		transform-origin: center;
	}

	@media (max-width: 1040px) {
		nav,
		header > div > :global(.press) {
			display: none;
		}

		nav + .languages {
			margin-left: auto;
		}

		details {
			display: block;
		}
	}

	/* With links to sections, a wide screen is needed to keep them on one line */
	@media (min-width: 1041px) and (max-width: 1160px) {
		.many nav,
		.many > div > :global(.press) {
			display: none;
		}

		.many nav + .languages {
			margin-left: auto;
		}

		.many details {
			display: block;
		}
	}

	@media (max-width: 350px) {
		header > div {
			gap: 4px;
			padding: 0 16px;
		}
	}
</style>
