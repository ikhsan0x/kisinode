<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import DeveloperTabs from '#lib/desktop/developer/DeveloperTabs.svelte';
	import JobForm from '#lib/desktop/developer/JobForm.svelte';
	import JobList from '#lib/desktop/developer/JobList.svelte';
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
		<div class="columns jobs">
			<JobList />
			<JobForm />
		</div>
	{:else if app.status}
		<Panel title={text.tabs.scheduled}><p role="status">{soonText()}</p></Panel>
	{/if}
</Page>

<style>
	.jobs {
		--columns: minmax(0, 3fr) minmax(320px, 2fr);
		align-items: start;
	}
</style>
