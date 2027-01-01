<script lang="ts">
	/** How to run a validator on a server of one's own. */
	import { onMount } from 'svelte';
	import logo from '../assets/logo.svg';
	import Bar from '../landing/Bar.svelte';
	import { wallet } from '../landing/wallet.svelte.ts';
	import { settings, type SettingsLanguage } from '../settings.svelte.ts';
	import { docsPath } from '../docs/paths.ts';
	import { SOURCE } from '../source.ts';
	import Command from './Command.svelte';
	import { guide } from './texts.ts';

	let {
		language,
		released
	}: {
		language: SettingsLanguage;
		/** False before the first release, when there is nothing to download yet. */
		released: boolean;
	} = $props();
	const texts = $derived(guide[language]);

	const SITE = 'https://kisinode.kevincode.space';
	const FAUCET = 'https://faucet.kevincode.space';
	const INSTALL = `curl -fsSL ${SITE}/install.sh | sudo sh`;
	const DASHBOARD = 'http://localhost:5476';
	const DISCONNECT = 'sudo kisinode dashboard disconnect';

	/** Done once, in this order. */
	const steps = ['server', 'install', 'dashboard', 'fund', 'register'] as const;
	/** Looked up later, when needed. */
	const later = ['domain', 'update', 'backup', 'problems'] as const;

	onMount(() => {
		settings.applyTheme();
		wallet.choose();
		document.documentElement.lang = language;
	});
</script>

<svelte:head>
	<title>{texts.title}</title>
	<meta name="description" content={texts.description} />
	<link rel="canonical" href="{SITE}{texts.path}" />
	<link rel="alternate" hreflang="en" href="{SITE}{guide.en.path}" />
	<link rel="alternate" hreflang="id" href="{SITE}{guide.id.path}" />
	<link rel="alternate" hreflang="x-default" href="{SITE}{guide.en.path}" />
	<meta property="og:type" content="article" />
	<meta property="og:site_name" content="Kisinode" />
	<meta property="og:title" content={texts.title} />
	<meta property="og:description" content={texts.description} />
	<meta property="og:url" content="{SITE}{texts.path}" />
	<meta property="og:image" content="{SITE}/share.png" />
	<meta property="og:image:width" content="1200" />
	<meta property="og:image:height" content="630" />
	<meta name="twitter:card" content="summary_large_image" />
</svelte:head>

{#snippet command(text: string)}
	<Command {text} copy={texts.copy} copied={texts.copied} />
{/snippet}

{#snippet warning()}
	<div class="warning">
		<strong>{texts.warning.title}</strong>
		<p>{texts.warning.text}</p>
	</div>
{/snippet}

{#snippet unreleased()}
	{#if !released}<p class="important">{texts.unreleased}</p>{/if}
{/snippet}

{#snippet numbered(list: string[])}
	<ol class="order">
		{#each list as item (item)}<li>{item}</li>{/each}
	</ol>
{/snippet}

<div class="landing guide">
	<a class="skip" href="#content">{texts.skip}</a>
	<Bar texts={texts.bar} {language} pages={{ en: guide.en.path, id: guide.id.path }} home={texts.home} />
	<main id="content">
		<div class="intro" id="top">
			<h1>{texts.heading}</h1>
			<p class="lead">{texts.lead}</p>
			{@render unreleased()}
			{@render command(INSTALL)}
			<p class="small-text">{texts.after}</p>
			{@render warning()}
		</div>

		<div class="columns">
			<nav aria-label={texts.contents}>
				<p>{texts.contents}</p>
				<ol>
					{#each steps as id, i (id)}
						<li><a href="#{id}"><span>{i + 1}</span>{texts[id].short}</a></li>
					{/each}
				</ol>
				<ul>
					{#each later as id (id)}
						<li><a href="#{id}">{texts[id].short}</a></li>
					{/each}
				</ul>
			</nav>

			<div class="content">
				<section class="step" id="server">
					<span class="hexagon" aria-hidden="true">1</span>
					<h2>{texts.server.title}</h2>
					<div class="body">
						<p>{texts.server.text}</p>
						<dl>
							{#each texts.server.needs as [name, value] (name)}
								<div><dt>{name}</dt><dd>{value}</dd></div>
							{/each}
						</dl>
						<p>{texts.server.terms}</p>
					</div>
				</section>

				<section class="step" id="install">
					<span class="hexagon" aria-hidden="true">2</span>
					<h2>{texts.install.title}</h2>
					<div class="body">
						<p>{texts.install.text}</p>
						{@render unreleased()}
						{@render command(INSTALL)}
						<p>{texts.install.does}</p>
						<ul>
							{#each texts.install.list as item (item)}<li>{item}</li>{/each}
						</ul>
						<p class="important">{texts.install.words}</p>
						<p>{texts.install.own}</p>
					</div>
				</section>

				<section class="step" id="dashboard">
					<span class="hexagon" aria-hidden="true">3</span>
					<h2>{texts.dashboard.title}</h2>
					<div class="body">
						<p>{texts.dashboard.text}</p>
						{@render command(texts.dashboard.command)}
						<p>{texts.dashboard.open}</p>
						{@render command(DASHBOARD)}
						<p>{texts.dashboard.code}</p>
					</div>
				</section>

				<section class="step" id="fund">
					<span class="hexagon" aria-hidden="true">4</span>
					<h2>{texts.fund.title}</h2>
					<div class="body">
						<p>{texts.fund.text}</p>
						<ul>
							{#each texts.fund.parts as [amount, text] (amount)}<li><b>{amount}</b> {text}</li>{/each}
						</ul>
						<p>{texts.fund.faucet} <a href="{FAUCET}?l={language}">faucet.kevincode.space</a></p>
						<p>{texts.fund.faucetAfter}</p>
					</div>
				</section>

				<section class="step last" id="register">
					<span class="hexagon" aria-hidden="true">5</span>
					<h2>{texts.register.title}</h2>
					<div class="body">
						<p>{texts.register.text}</p>
						<p class="important">{texts.register.fixed}</p>
						<p>{texts.register.wait}</p>
						<dl>
							{#each texts.register.states as [name, value] (name)}
								<div><dt>{name}</dt><dd>{value}</dd></div>
							{/each}
						</dl>
					</div>
				</section>

				<p class="later">{texts.later}</p>

				<section id="domain">
					<h2>{texts.domain.title}</h2>
					<div class="body">
						<p>{texts.domain.optional}</p>
						<p>{texts.domain.text}</p>
						{@render command(texts.domain.command)}
						{@render numbered(texts.domain.steps)}
						<p>{texts.domain.sees}</p>
						<p>{texts.domain.remove}</p>
						{@render command(DISCONNECT)}
					</div>
				</section>

				<section id="update">
					<h2>{texts.update.title}</h2>
					<div class="body">
						<p>{texts.update.text}</p>
						{@render command(INSTALL)}
					</div>
				</section>

				<section id="backup">
					<h2>{texts.backup.title}</h2>
					<div class="body">
						<p>{texts.backup.text}</p>
						<ul>
							{#each texts.backup.files as file (file)}<li><code>{file}</code></li>{/each}
						</ul>
						{@render warning()}
						<p>{texts.backup.move}</p>
						{@render numbered(texts.backup.steps)}
					</div>
				</section>

				<section id="problems">
					<h2>{texts.problems.title}</h2>
					<div class="body">
						{#each texts.problems.list as [question, line] (question)}
							<h3>{question}</h3>
							{@render command(line)}
						{/each}
						<h3>{texts.problems.uninstallTitle}</h3>
						<p>{texts.problems.uninstall}</p>
						{@render command(texts.problems.uninstallCommand)}
					</div>
				</section>
			</div>
		</div>
	</main>

	<footer>
		<img src={logo} alt="" width="56" height="56" loading="lazy" />
		<ul>
			<li><a href={texts.home}>{texts.footer.home}</a></li>
			<li><a href={docsPath(language, 'spec/staking')}>{texts.footer.staking}</a></li>
			<li><a href={docsPath(language)}>{texts.footer.docs}</a></li>
			<li><a href="{FAUCET}?l={language}">{texts.footer.faucet}</a></li>
			<li><a href={SOURCE}>{texts.footer.code}</a></li>
		</ul>
	</footer>
</div>

<style>
	.guide {
		overflow-x: clip;
		font-size: 17px;
		line-height: 1.6;
	}

	:global(html) {
		scroll-padding-top: 84px;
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

	main {
		max-width: 1040px;
		margin: 0 auto;
		padding: 0 20px;
	}

	.intro,
	.content {
		max-width: 720px;
		min-width: 0;
	}

	.intro {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 20px;
		padding: 112px 0 clamp(48px, 7vw, 80px);
	}

	h1 {
		margin: 0;
		font-size: clamp(36px, 5.6vw, 60px);
		font-weight: 700;
		line-height: 1.08;
		letter-spacing: -0.03em;
		text-wrap: balance;
	}

	.lead {
		max-width: 34em;
		color: var(--muted);
		font-size: clamp(18px, 1.6vw, 20px);
	}

	.small-text {
		margin-top: -12px;
		color: var(--muted);
		font-size: 15px;
	}

	.warning {
		display: grid;
		gap: 4px;
		padding: 16px 18px;
		border: 2px solid var(--red);
		border-radius: 12px;
	}

	.warning strong {
		color: var(--red);
		line-height: 1.35;
		text-wrap: balance;
	}

	nav {
		display: none;
	}

	h2 {
		margin: 0;
		font-size: clamp(24px, 3vw, 30px);
		font-weight: 700;
		line-height: 1.2;
		letter-spacing: -0.015em;
		text-wrap: balance;
	}

	h3 {
		margin: 12px 0 -4px;
		font-size: 17px;
		font-weight: 600;
	}

	/* The steps hang on one line, like blocks of a chain */
	.step {
		position: relative;
		display: grid;
		grid-template-columns: 44px minmax(0, 1fr);
		align-items: center;
		gap: 16px 14px;
		padding-bottom: 56px;
	}

	.hexagon {
		display: grid;
		place-items: center;
		width: 44px;
		height: 50px;
		background: var(--mine);
		clip-path: polygon(50% 0, 100% 25%, 100% 75%, 50% 100%, 0 75%, 0 25%);
		color: #fff;
		font-size: 20px;
		font-weight: 700;
	}

	.step > .body {
		grid-column: 1 / -1;
	}

	.body {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 14px;
		min-width: 0;
	}

	ul,
	ol {
		display: grid;
		gap: 6px;
	}

	.body ul {
		padding-left: 20px;
		list-style: disc;
	}

	.order {
		padding-left: 22px;
		list-style: decimal;
	}

	li::marker {
		color: var(--muted);
	}

	code {
		font-family: var(--mono);
		font-size: 15px;
		overflow-wrap: anywhere;
	}

	dl > div {
		display: grid;
		gap: 0 20px;
		padding: 10px 0;
		border-top: 1px solid var(--line);
	}

	dl > div:last-child {
		border-bottom: 1px solid var(--line);
	}

	dt {
		font-weight: 600;
	}

	dd {
		color: var(--muted);
	}

	.important {
		font-weight: 700;
	}

	.later {
		margin-bottom: 32px;
		padding-top: 32px;
		border-top: 2px solid var(--line);
		color: var(--muted);
		font-size: 19px;
	}

	section:not(.step) {
		padding-bottom: 48px;
	}

	section:not(.step) .body {
		margin-top: 16px;
	}

	footer {
		display: grid;
		justify-items: center;
		gap: 20px;
		padding: 56px 20px 40px;
	}

	footer ul {
		display: flex;
		flex-wrap: wrap;
		justify-content: center;
		gap: 0;
	}

	footer a {
		display: flex;
		align-items: center;
		min-height: 44px;
		padding: 0 14px;
		color: var(--muted);
	}

	@media (min-width: 600px) {
		.step > .body {
			grid-column: 2;
		}

		.step:not(.last)::before {
			content: '';
			position: absolute;
			top: 56px;
			bottom: 6px;
			left: 21px;
			width: 2px;
			background: var(--line);
		}

		dl > div {
			grid-template-columns: minmax(0, 12rem) minmax(0, 1fr);
		}
	}

	@media (min-width: 1000px) {
		.columns {
			display: grid;
			grid-template-columns: minmax(0, 720px) 1fr;
			gap: 64px;
		}

		/* Beside the steps, and stays there on the way down */
		nav {
			position: sticky;
			top: 96px;
			display: grid;
			gap: 8px;
			align-self: start;
			grid-column: 2;
			grid-row: 1;
			font-size: 15px;
		}

		.content {
			grid-column: 1;
			grid-row: 1;
		}

		nav p {
			font-weight: 700;
		}

		nav ul,
		nav ol {
			gap: 0;
		}

		nav ul {
			padding-top: 8px;
			border-top: 1px solid var(--line);
		}

		nav a {
			display: flex;
			gap: 10px;
			padding: 6px 0;
			color: var(--muted);
			text-decoration: none;
		}

		nav a:hover {
			color: var(--text);
		}

		nav span {
			min-width: 1ch;
		}
	}
</style>
