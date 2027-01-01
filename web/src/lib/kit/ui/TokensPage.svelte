<script lang="ts">
	/** Around the pages of tokens and unique tokens, on both websites. */
	import type { Snippet } from 'svelte';
	import SubTabs from '#lib/desktop/SubTabs.svelte';
	import { pick } from '#lib/desktop/texts/index.ts';
	import Page from '#lib/ui/Page.svelte';
	import { here, isDesktop, type Path } from '#lib/view.ts';
	import * as common from '../texts/common.ts';
	import * as tokens from '../texts/tokens.ts';
	import * as unique from '../texts/unique.ts';
	import KitGate from './KitGate.svelte';

	interface Props {
		title: string;
		/** Where the arrow leads. On computers, pages with tabs have none. */
		back?: Path;
		/** Whether it is one of the pages that the tabs of a computer lead to. */
		tabs?: boolean;
		/** On a computer: uses the whole width. */
		wide?: boolean;
		children: Snippet;
	}

	let { title, back, tabs = false, wide = false, children }: Props = $props();

	const tabbed = $derived(tabs && isDesktop());
	const links = $derived([
		{ href: here('/tokens'), label: pick(tokens).create.create },
		{ href: here('/tokens/unique'), label: pick(unique).unique.title },
		{ href: here('/tokens/collections'), label: pick(unique).unique.made }
	]);
</script>

<Page
	title={tabbed ? pick(common).menu.tokens : title}
	back={tabbed || back === undefined ? undefined : here(back)}
	{wide}
>
	{#if tabbed}<SubTabs label={pick(common).menu.tokens} tabs={links} />{/if}
	<KitGate>
		<div class="column">{@render children()}</div>
	</KitGate>
</Page>

<style>
	.column {
		display: flex;
		flex-direction: column;
		gap: 14px;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	:global(.desktop) .column {
		gap: 16px;
	}
</style>
