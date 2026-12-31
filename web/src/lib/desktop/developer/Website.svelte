<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { docsPath } from '#lib/docs/paths.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import Panel from '../Panel.svelte';
	import * as texts from '../texts/developer.ts';
	import { pick } from '../texts/index.ts';
	import CopyText from './CopyText.svelte';
	import Highlight from './Highlight.svelte';
	import { sample } from './sample.ts';

	const text = $derived(pick(texts));
</script>

<Panel title={text.website} flex="2 1 340px">
	{#snippet aside()}<a class="link" href={docsPath(settings.language, 'spec/dapps')} target="_blank" rel="noreferrer">{text.guide}</a>{/snippet}
	{#await app.call('readAddress', app.address) then { hex }}
		<!-- svelte-ignore a11y_no_noninteractive_tabindex (scrolls with the keys) -->
		<div class="scroller" role="region" aria-label={text.website} tabindex="0">
			<pre><Highlight code={sample(hex).replaceAll('\t', '  ')} /></pre>
		</div>
		<div class="line">
			<CopyText label={text.copyCode} text={sample(hex)} />
			<p class="muted small">{text.websiteNote}</p>
		</div>
	{/await}
</Panel>

<style>
	.scroller {
		border: 1px solid var(--line);
		border-radius: 10px;
		background: var(--ground);
	}

	pre {
		width: max-content;
		margin: 0;
		padding: 14px 16px;
		font: 400 13px/1.55 var(--mono);
	}

	.line {
		display: flex;
		align-items: center;
		gap: 12px;
		margin-top: 12px;
	}

	.line :global(.button) {
		flex: none;
	}
</style>
