<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import DeveloperTabs from '#lib/desktop/developer/DeveloperTabs.svelte';
	import RandomPanel from '#lib/desktop/developer/RandomPanel.svelte';
	import Panel from '#lib/desktop/Panel.svelte';
	import * as texts from '#lib/desktop/texts/developer.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { soonText } from '#lib/nameService.ts';
	import Page from '#lib/ui/Page.svelte';

	const text = $derived(pick(texts));
</script>

<Page title={text.title} wide>
	<DeveloperTabs />
	{#if app.status?.services}
		<RandomPanel />
	{:else if app.status}
		<Panel title={text.tabs.random}><p role="status">{soonText()}</p></Panel>
	{/if}
</Page>
