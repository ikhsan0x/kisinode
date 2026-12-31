<script lang="ts">
	/** One page of the documentation. */
	import type { PageData } from '../../routes/docs/[...slug]/$types';
	import type { SettingsLanguage } from '../settings.svelte';
	import { docsPath } from './paths.ts';
	import { docs } from './texts.ts';

	let { language, data }: { language: SettingsLanguage; data: PageData } = $props();
	const texts = $derived(docs[language]);
	const doc = $derived(data.page);

	const SITE = 'https://kisinode.kevincode.space';
	/** English text in the Indonesian section is not a translation, so search engines get the
	 * English address. */
	const canonical = $derived(`${SITE}${docsPath(doc.translated ? language : 'en', doc.slug)}`);
	const title = $derived(`${doc.title} | Kisinode`);

	let status = $state('');
	let timer: ReturnType<typeof setTimeout>;

	/** The buttons are part of the HTML of the page, so one listener serves all of them. */
	async function copy(event: MouseEvent) {
		const button = (event.target as Element).closest<HTMLButtonElement>('button[data-copy]');
		const code = button?.parentElement?.querySelector('code');
		if (!button || !code) return;
		try {
			await navigator.clipboard.writeText(code.textContent!.replace(/\n$/, ''));
		} catch {
			// Not allowed here, so at least mark it for copying by hand
			getSelection()?.selectAllChildren(code);
			return;
		}
		const words = docs[doc.translated ? language : 'en'];
		button.textContent = status = words.copied;
		clearTimeout(timer);
		timer = setTimeout(() => {
			button.textContent = words.copy;
			status = '';
		}, 2000);
	}
</script>

<svelte:head>
	<title>{title}</title>
	<meta name="description" content={doc.description} />
	<link rel="canonical" href={canonical} />
	{#if doc.group === 'guides'}
		<link rel="alternate" hreflang="en" href="{SITE}{docsPath('en', doc.slug)}" />
		<link rel="alternate" hreflang="id" href="{SITE}{docsPath('id', doc.slug)}" />
		<link rel="alternate" hreflang="x-default" href="{SITE}{docsPath('en', doc.slug)}" />
	{/if}
	<meta property="og:type" content="article" />
	<meta property="og:site_name" content="Kisinode" />
	<meta property="og:title" content={title} />
	<meta property="og:description" content={doc.description} />
	<meta property="og:url" content={canonical} />
	<meta property="og:image" content="{SITE}/share.png" />
	<meta property="og:image:width" content="1200" />
	<meta property="og:image:height" content="630" />
	<meta name="twitter:card" content="summary_large_image" />
</svelte:head>

<div class="columns">
	<div class="column">
		{#if !doc.translated}<p class="english">{texts.englishOnly}</p>{/if}
		<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
		<article lang={doc.translated ? undefined : 'en'} onclick={copy}>
			<!-- Built from the Markdown files of this repository, with raw HTML escaped, see
			     lib/server/docs/render.ts. Nothing from visitors or other websites gets here -->
			{@html doc.html}
		</article>
		<span class="status" role="status">{status}</span>

		<p class="source"><a href={doc.github}>{texts.github}</a></p>
		<nav class="pages" aria-label={texts.name}>
			{#if data.page.previous}
				<a href={docsPath(language, data.page.previous.slug)} rel="prev">
					<span>{texts.previous}</span>{data.page.previous.title}
				</a>
			{/if}
			{#if data.page.next}
				<a class="next" href={docsPath(language, data.page.next.slug)} rel="next">
					<span>{texts.next}</span>{data.page.next.title}
				</a>
			{/if}
		</nav>
	</div>

	{#if doc.toc.length > 1}
		<nav class="toc" aria-label={texts.onThisPage}>
			<p>{texts.onThisPage}</p>
			<ul>
				{#each doc.toc as { id, text, depth } (id)}
					<li class={{ deeper: depth === 3 }}><a href="#{id}">{text}</a></li>
				{/each}
			</ul>
		</nav>
	{/if}
</div>

<style>
	.column {
		max-width: 760px;
		min-width: 0;
	}

	.english {
		margin-bottom: 20px;
		padding: 10px 14px;
		border-radius: 10px;
		background: var(--cell);
		font-size: 15px;
	}

	.english:empty {
		display: none;
	}

	article {
		overflow-wrap: break-word;
	}

	article :global(h1) {
		margin: 0 0 20px;
		font-size: clamp(32px, 4.4vw, 44px);
		line-height: 1.12;
		letter-spacing: -0.025em;
		text-wrap: balance;
	}

	article :global(:is(h2, h3, h4)) {
		margin: 40px 0 12px;
		line-height: 1.25;
		letter-spacing: -0.01em;
		text-wrap: balance;
	}

	article :global(h2) {
		font-size: clamp(23px, 2.6vw, 27px);
	}

	article :global(h3) {
		margin-top: 28px;
		font-size: 20px;
	}

	article :global(h4) {
		font-size: 17px;
	}

	article :global(.self) {
		margin-left: 8px;
		padding: 0 4px;
		color: var(--muted);
		font-weight: 400;
		text-decoration: none;
		opacity: 0;
	}

	article :global(:is(h2, h3, h4):hover .self),
	article :global(.self:focus-visible) {
		opacity: 1;
	}

	/* Without a mouse there is nothing to hover */
	@media (hover: none) {
		article :global(.self) {
			opacity: 0.6;
		}
	}

	article :global(:is(p, ul, ol, blockquote, .table, .code, .facts)) {
		margin: 0 0 16px;
	}

	article :global(:is(ul, ol)) {
		padding-left: 24px;
	}

	article :global(ul) {
		list-style: disc;
	}

	article :global(ol) {
		list-style: decimal;
	}

	article :global(li) {
		margin-bottom: 6px;
	}

	article :global(li > :is(ul, ol)) {
		margin: 6px 0 0;
	}

	article :global(li::marker) {
		color: var(--muted);
	}

	article :global(blockquote) {
		padding: 2px 16px;
		border-left: 3px solid var(--line);
		color: var(--muted);
	}

	article :global(code) {
		font-family: var(--mono);
		font-size: 0.88em;
		overflow-wrap: anywhere;
	}

	article :global(:not(pre) > code) {
		padding: 1px 5px;
		border-radius: 5px;
		background: var(--cell);
	}

	article :global(.code) {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		justify-items: end;
		border-radius: 12px;
		background: var(--panel);
		box-shadow: inset 0 0 0 1px var(--line);
	}

	/* The button has its own row, so that it never covers the code */
	article :global(.code button) {
		grid-row: 1;
		min-width: 80px;
		min-height: 36px;
		margin: 6px 6px 0;
		padding: 0 12px;
		border-radius: 8px;
		background: var(--cell);
		font-size: 14px;
		font-weight: 600;
	}

	article :global(pre) {
		justify-self: stretch;
		margin: 0;
		padding: 8px 16px 14px;
		overflow-x: auto;
		line-height: 1.55;
		tab-size: 2;
	}

	article :global(pre code) {
		font-size: 14px;
		overflow-wrap: normal;
	}

	article :global(.table) {
		overflow-x: auto;
	}

	article :global(table) {
		width: 100%;
		border-collapse: collapse;
		font-size: 15px;
		line-height: 1.45;
		font-variant-numeric: tabular-nums;
	}

	article :global(:is(th, td)) {
		min-width: 6.5em;
		padding: 9px 12px;
		border-bottom: 1px solid var(--line);
		text-align: left;
		vertical-align: top;
		overflow-wrap: normal;
	}

	article :global(td code) {
		overflow-wrap: normal;
	}

	article :global([align='right']) {
		text-align: right;
	}

	article :global([align='center']) {
		text-align: center;
	}

	article :global(th) {
		border-bottom-width: 2px;
	}

	article :global(:is(th, td):first-child) {
		padding-left: 0;
	}

	article :global(.facts) {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 28px;
		padding: 12px 0;
		border-block: 1px solid var(--line);
		font-size: 15px;
	}

	article :global(.facts div) {
		display: flex;
		gap: 8px;
	}

	article :global(.facts dt) {
		color: var(--muted);
	}

	article :global(.facts dd) {
		font-weight: 600;
	}

	.status {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
	}

	.source {
		margin-top: 40px;
		font-size: 15px;
	}

	.source a {
		display: inline-flex;
		align-items: center;
		min-height: 44px;
		color: var(--muted);
	}

	.pages {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		gap: 12px;
		padding-top: 16px;
		border-top: 1px solid var(--line);
	}

	.pages a {
		display: grid;
		max-width: 100%;
		padding: 8px 0;
		font-weight: 600;
		line-height: 1.35;
		text-decoration: none;
	}

	.pages span {
		color: var(--muted);
		font-size: 14px;
		font-weight: 400;
	}

	.next {
		margin-left: auto;
		text-align: right;
	}

	.toc {
		display: none;
	}

	@media (min-width: 1180px) {
		.columns {
			display: grid;
			grid-template-columns: minmax(0, 1fr) 210px;
			gap: 40px;
			align-items: start;
		}

		.toc {
			position: sticky;
			top: 92px;
			display: block;
			max-height: calc(100dvh - 110px);
			overflow-y: auto;
			font-size: 14px;
			line-height: 1.35;
		}

		.toc p {
			margin-bottom: 6px;
			font-weight: 700;
		}

		.toc a {
			display: block;
			padding: 5px 0;
			color: var(--muted);
			text-decoration: none;
			overflow-wrap: break-word;
		}

		.toc a:hover {
			color: var(--text);
		}

		.deeper a {
			padding-left: 12px;
		}
	}
</style>
