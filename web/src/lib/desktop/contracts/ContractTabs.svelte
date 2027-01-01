<script lang="ts">
	import { createTokenPath } from '#lib/kit/paths.ts';
	import type { Snippet } from 'svelte';
	import { page } from '$app/state';
	import { here } from '#lib/view.ts';
	import SubTabs from '../SubTabs.svelte';
	import * as texts from '../texts/contracts.ts';
	import { pick } from '../texts/index.ts';

	let { aside }: { aside?: Snippet } = $props();

	const text = $derived(pick(texts));
	/** Both show the same page. */
	const use = $derived(
		page.url.pathname === here('/contracts/use') ? here('/contracts/use') : here('/contracts')
	);
</script>

<SubTabs
	label={text.title}
	tabs={[
		{ href: use, label: text.use },
		{ href: here('/contracts/deploy'), label: text.deploy },
		{ href: here(createTokenPath()), label: text.token }
	]}
	{aside}
/>
