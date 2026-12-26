<script lang="ts">
	import { here } from '#lib/view.ts';
	import SubTabs from '../SubTabs.svelte';
	import * as texts from '../texts/developer.ts';
	import { pick } from '../texts/index.ts';

	const text = $derived(pick(texts));
</script>

<SubTabs
	label={text.title}
	tabs={[
		{ href: here('/developer'), label: text.tabs.tools },
		{ href: here('/developer/scheduled'), label: text.tabs.scheduled },
		{ href: here('/developer/random'), label: text.tabs.random }
	]}
/>
