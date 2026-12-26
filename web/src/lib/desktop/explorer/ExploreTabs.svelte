<script lang="ts">
	import { page } from '$app/state';
	import { here } from '#lib/view.ts';
	import SubTabs from '../SubTabs.svelte';
	import * as texts from '../texts/explorer.ts';
	import { pick } from '../texts/index.ts';

	const text = $derived(pick(texts));
	/** Links from phones lead to the longer path, which shows the same. */
	const blocks = $derived(
		page.url.pathname === here('/explore/blocks') ? here('/explore/blocks') : here('/explore')
	);
</script>

<SubTabs
	label={text.title}
	tabs={[
		{ href: blocks, label: text.blocks },
		{ href: here('/explore/transactions'), label: text.transactions },
		{ href: here('/explore/accounts'), label: text.accounts },
		{ href: here('/explore/tokens'), label: text.tokens }
	]}
/>
