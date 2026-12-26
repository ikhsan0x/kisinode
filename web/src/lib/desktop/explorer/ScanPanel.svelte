<script lang="ts">
	/** A list from KisiScan with pages, or the reason why there is none. */
	import type { Snippet } from 'svelte';
	import { page } from '$app/state';
	import { kisiscan } from '#lib/kisiscan.svelte.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import Panel from '../Panel.svelte';
	import * as texts from '../texts/explorer.ts';
	import { pick } from '../texts/index.ts';

	interface Props {
		title: string;
		/** At the right of the title. */
		note?: string;
		state: 'loading' | 'silent' | 'empty' | 'ready';
		/** Text for an empty first page. */
		empty: string;
		/** Counted from 1. */
		number: number;
		/** Missing if nobody knows. */
		last?: number;
		hasMore: boolean;
		children: Snippet;
	}

	let { title, note, state, empty, number, last, hasMore, children }: Props = $props();

	const text = $derived(pick(texts));
	const href = (number: number) => (number > 1 ? `?page=${number}` : page.url.pathname);
</script>

{#snippet aside()}{#if note}<span class="small muted">{note}</span>{/if}{/snippet}

<Panel {title} {aside}>
	{#if state === 'ready'}
		{@render children()}
	{:else}
		<p class="muted" role="status">
			{#if state === 'loading'}
				{t().common.loading}
			{:else if state === 'empty'}
				{number > 1 ? text.nothing : empty}
			{:else}
				{kisiscan.site ? text.silent : text.noScan}
			{/if}
		</p>
	{/if}
	{#if state !== 'silent'}
		<div class="foot">
			<p class="small muted">{text.fromScan}</p>
			{#if number > 1 || hasMore}
				<nav aria-label={text.pages}>
					{#if number > 1}<a class="button quiet fit small" href={href(number - 1)}>{text.before}</a>{/if}
					<span class="small muted numeric">
						{last ? text.pageOf(number, last) : text.page(number)}
					</span>
					{#if hasMore}<a class="button quiet fit small" href={href(number + 1)}>{text.after}</a>{/if}
				</nav>
			{/if}
		</div>
	{/if}
</Panel>

<style>
	.foot {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 10px 20px;
		margin-top: 14px;
	}

	nav {
		display: flex;
		align-items: center;
		gap: 12px;
	}
</style>
