<script lang="ts">
	import { SOURCE } from '#lib/source.ts';
	import { onMount } from 'svelte';
	import { resolve } from '$app/paths';
	import logo from '../assets/logo.svg';
	import { settings, type SettingsLanguage } from '../settings.svelte.ts';
	import Icon from '../ui/Icon.svelte';
	import Bar from './Bar.svelte';
	import Contract from './Contract.svelte';
	import Opening from './Opening.svelte';
	import Passing from './Passing.svelte';
	import Sizes from './Sizes.svelte';
	import Supply from './Supply.svelte';
	import Voting from './Voting.svelte';
	import { rise } from './motion.ts';
	import { landing } from './texts.ts';
	import { wallet } from './wallet.svelte.ts';

	let { language }: { language: SettingsLanguage } = $props();
	const texts = $derived(landing[language]);

	const SITE = 'https://kisinode.kevincode.space';
	const EXPLORER = 'https://kisiscan.kevincode.space';
	const FAUCET = 'https://faucet.kevincode.space';
	const targets = $derived([wallet.href, `${FAUCET}?l=${language}`, EXPLORER]);

	onMount(() => {
		settings.applyTheme();
		wallet.choose();
		document.documentElement.lang = language;
		// Links within the page glide, but a page that opens at a section is there at once
		const timer = setTimeout(() => document.documentElement.classList.add('glide'), 200);
		return () => {
			clearTimeout(timer);
			document.documentElement.classList.remove('glide');
		};
	});
</script>

<svelte:head>
	<title>{texts.title}</title>
	<meta name="description" content={texts.description} />
	<link rel="canonical" href="{SITE}{texts.path}" />
	<link rel="alternate" hreflang="en" href="{SITE}{landing.en.path}" />
	<link rel="alternate" hreflang="id" href="{SITE}{landing.id.path}" />
	<link rel="alternate" hreflang="x-default" href="{SITE}{landing.en.path}" />
	<meta property="og:type" content="website" />
	<meta property="og:site_name" content="Kisinode" />
	<meta property="og:title" content={texts.title} />
	<meta property="og:description" content={texts.description} />
	<meta property="og:url" content="{SITE}{texts.path}" />
	<meta property="og:image" content="{SITE}/share.png" />
	<meta property="og:image:width" content="1200" />
	<meta property="og:image:height" content="630" />
	<meta name="twitter:card" content="summary_large_image" />
</svelte:head>

<!-- Keeps "post-quantum" on one line -->
{#snippet words(title: string)}
	{#each title.split(' ') as word, i (i)}{i > 0 ? ' ' : ''}<span class="word">{word}</span>{/each}
{/snippet}

{#snippet head(title: string, text?: string)}
	<div class="head" {@attach rise}>
		<h2>{@render words(title)}</h2>
		{#if text}<p>{text}</p>{/if}
	</div>
{/snippet}

{#snippet points(list: string[])}
	<ul class="points">
		{#each list as point (point)}
			<li {@attach rise}><Icon name="check" size={20} width={2.6} />{point}</li>
		{/each}
	</ul>
{/snippet}

<div class="landing">
	<a class="skip" href="#content">{texts.skip}</a>
	<Bar {texts} {language} />
	<main id="content">
		<section class="hero" id="top">
			<div class="wrap">
				<div class="words">
					<h1>{@render words(texts.hero.title)}</h1>
					<p class="lead">{texts.hero.text}</p>
					<p class="actions">
						<a class="press" href={wallet.href}>{texts.open}</a>
						<a class="press quiet" href="#how">{texts.hero.how}</a>
					</p>
					<p class="note">{texts.hero.note}</p>
				</div>
				<Opening {texts} {language} />
			</div>
		</section>

		<section id="how">
			<div class="wrap">
				{@render head(texts.how.title, texts.how.text)}
				<Passing {texts} />
				{@render points(texts.how.points)}
			</div>
		</section>

		<section class="tinted" id="quantum">
			<div class="wrap split">
				{@render head(texts.quantum.title, texts.quantum.text)}
				<Sizes {texts} {language} />
			</div>
		</section>

		<section id="finality">
			<div class="wrap">
				{@render head(texts.finality.title, texts.finality.text)}
				<Voting {texts} />
			</div>
		</section>

		<section class="tinted" id="staking">
			<div class="wrap split reverse">
				<div>
					{@render head(texts.staking.title, texts.staking.text)}
					{@render points(texts.staking.points)}
				</div>
				<Supply {texts} {language} />
			</div>
		</section>

		<section id="contracts">
			<div class="wrap">
				{@render head(texts.contracts.title, texts.contracts.text)}
				<Contract {texts} {language} />
				<p class="more"><a href="{SOURCE}/docs/CONTRACTS.md">{texts.contracts.guide}</a></p>
			</div>
		</section>

		<section class="tinted" id="start">
			<div class="wrap">
				{@render head(texts.start.title)}
				<ol class="steps">
					{#each texts.start.steps as [name, text, action], i (name)}
						<li {@attach rise}>
							<b class="count">{i + 1}</b>
							<h3>{name}</h3>
							<p>{text}</p>
							<a href={targets[i]}>{action}</a>
						</li>
					{/each}
				</ol>
			</div>
		</section>

		<section id="limits">
			<div class="wrap split">
				{@render head(texts.limits.title)}
				<dl class="limits">
					{#each texts.limits.list as [name, text] (name)}
						<div {@attach rise}>
							<dt>{name}</dt>
							<dd>{text}</dd>
						</div>
					{/each}
				</dl>
			</div>
		</section>

		<section class="tinted" id="questions">
			<div class="wrap split">
				{@render head(texts.questions.title)}
				<div>
					{#each texts.questions.list as [question, answer] (question)}
						<details>
							<summary><h3>{question}</h3><Icon name="plus" size={22} /></summary>
							<p>{answer}</p>
						</details>
					{/each}
				</div>
			</div>
		</section>
	</main>

	<footer>
		<div class="wrap">
			<img src={logo} alt="" width="96" height="96" loading="lazy" />
			<h2>{texts.end.title}</h2>
			<a class="press" href={wallet.href}>{texts.open}</a>
			<ul>
				<li><a href={SOURCE}>{texts.end.code}</a></li>
				<li><a href="{SOURCE}/docs">{texts.end.docs}</a></li>
				<li><a href={targets[1]}>{texts.end.faucet}</a></li>
				<li><a href={resolve('/bench')}>{texts.end.speed}</a></li>
			</ul>
		</div>
	</footer>
</div>

<style>
	.landing {
		--mine-text: #aaa0ff;
		overflow-x: clip;
		font-size: 17px;
		line-height: 1.55;
	}

	:global(:root[data-theme='light']) .landing {
		--mine-text: #4f3fd0;
	}

	:global(html) {
		scroll-padding-top: 84px;
	}

	:global(html.glide) {
		scroll-behavior: smooth;
	}

	:global(.spreading::view-transition-old(root)),
	:global(.spreading::view-transition-new(root)) {
		animation: none;
		mix-blend-mode: normal;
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

	.wrap {
		max-width: 1240px;
		margin: 0 auto;
		padding: 0 20px;
	}

	section {
		padding: clamp(72px, 9vw, 128px) 0;
	}

	.tinted {
		background: color-mix(in srgb, var(--panel) 55%, var(--ground));
	}

	h1 {
		font-size: clamp(42px, 5.6vw, 76px);
		font-weight: 700;
		line-height: 1.04;
		letter-spacing: -0.03em;
		text-wrap: balance;
	}

	h2 {
		font-size: clamp(32px, 4vw, 52px);
		font-weight: 700;
		line-height: 1.1;
		letter-spacing: -0.025em;
		text-wrap: balance;
	}

	.word {
		white-space: nowrap;
	}

	h3 {
		margin: 0;
		font-size: 20px;
		font-weight: 600;
		line-height: 1.3;
	}

	.hero {
		padding: 100px 0 56px;
	}

	.hero .wrap {
		display: grid;
		grid-template-columns: minmax(0, 1.05fr) minmax(0, 1fr);
		gap: 40px;
		align-items: center;
		min-height: min(720px, calc(100svh - 156px));
	}

	.words {
		display: grid;
		gap: 24px;
	}

	.lead {
		max-width: 30em;
		color: var(--muted);
		font-size: clamp(18px, 1.6vw, 21px);
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 12px;
	}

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

	.note {
		color: var(--muted);
		font-size: 15px;
	}

	.head {
		max-width: 720px;
		margin-bottom: clamp(32px, 4.5vw, 60px);
	}

	.head p {
		margin-top: 18px;
		color: var(--muted);
		font-size: clamp(17px, 1.45vw, 19px);
	}

	.split {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1.15fr);
		gap: 40px clamp(40px, 6vw, 96px);
		align-items: start;
	}

	.split .head {
		margin-bottom: 0;
	}

	.reverse {
		align-items: center;
	}

	.points {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(280px, 100%), 1fr));
		gap: 14px 40px;
		margin-top: 36px;
	}

	.points li {
		display: flex;
		gap: 12px;
	}

	.points :global(svg) {
		margin-top: 3px;
		color: var(--accent);
	}

	.split .points {
		grid-template-columns: minmax(0, 1fr);
		margin-top: 28px;
	}

	.more {
		margin-top: 28px;
	}

	.steps {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(280px, 100%), 1fr));
		gap: 40px 56px;
	}

	.steps li {
		display: grid;
		gap: 6px;
		align-content: start;
	}

	.steps p,
	.limits dd,
	details p {
		color: var(--muted);
	}

	.count {
		display: grid;
		place-items: center;
		width: 52px;
		height: 58px;
		margin-bottom: 12px;
		background: var(--mine);
		clip-path: polygon(50% 0, 100% 25%, 100% 75%, 50% 100%, 0 75%, 0 25%);
		color: #fff;
		font-size: 22px;
	}

	.steps a {
		display: inline-flex;
		align-items: center;
		justify-self: start;
		min-height: 44px;
	}

	.limits > div {
		padding: 20px 0;
		border-top: 1px solid var(--line);
	}

	.limits > div:first-child {
		padding-top: 4px;
		border-top: 0;
	}

	dt {
		font-size: 20px;
		font-weight: 600;
	}

	details {
		border-bottom: 1px solid var(--line);
	}

	summary {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
		min-height: 64px;
		padding: 12px 0;
		list-style: none;
		cursor: pointer;
	}

	summary::-webkit-details-marker {
		display: none;
	}

	summary :global(svg) {
		color: var(--muted);
		transition: transform 0.2s ease-out;
	}

	details[open] summary :global(svg) {
		transform: rotate(45deg);
	}

	details p {
		padding: 0 40px 22px 0;
	}

	footer {
		padding: clamp(72px, 9vw, 120px) 0 48px;
		text-align: center;
	}

	footer .wrap {
		display: grid;
		gap: 24px;
		justify-items: center;
	}

	footer ul {
		display: flex;
		flex-wrap: wrap;
		justify-content: center;
		margin-top: 40px;
	}

	footer li a {
		display: flex;
		align-items: center;
		min-height: 44px;
		padding: 0 14px;
		color: var(--muted);
	}

	:global(.rise) {
		opacity: 0;
		transform: translateY(22px);
		transition:
			opacity 0.6s ease-out,
			transform 0.7s cubic-bezier(0.2, 0.8, 0.2, 1);
	}

	:global(.rise.risen) {
		opacity: 1;
		transform: none;
	}

	@media (prefers-reduced-motion: no-preference) {
		.words > * {
			animation: enter 0.6s cubic-bezier(0.2, 0.8, 0.2, 1) backwards;
		}

		.words > :nth-child(2) {
			animation-delay: 0.08s;
		}

		.words > :nth-child(3) {
			animation-delay: 0.14s;
		}

		.words > :nth-child(4) {
			animation: fade 0.6s 0.3s ease-out backwards;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		:global(html.glide) {
			scroll-behavior: auto;
		}
	}

	@keyframes enter {
		from {
			opacity: 0;
			transform: translateY(20px);
		}
	}

	@keyframes fade {
		from {
			opacity: 0;
		}
	}

	@media (max-width: 860px) {
		.hero {
			padding-top: 96px;
		}

		.hero .wrap,
		.split {
			grid-template-columns: minmax(0, 1fr);
		}

		.hero .wrap {
			gap: 48px;
		}
	}
</style>
