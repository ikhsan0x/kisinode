<script lang="ts">
	import DeveloperTabs from '#lib/desktop/developer/DeveloperTabs.svelte';
	import Console from '#lib/desktop/developer/Console.svelte';
	import LiveEvents from '#lib/desktop/developer/LiveEvents.svelte';
	import Tools from '#lib/desktop/developer/Tools.svelte';
	import Website from '#lib/desktop/developer/Website.svelte';
	import Panel from '#lib/desktop/Panel.svelte';
	import * as texts from '#lib/desktop/texts/developer.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { rpc } from '#lib/rpc.ts';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';

	const text = $derived(pick(texts));
	const { url } = rpc;
</script>

<Page title={text.title} wide>
	<DeveloperTabs />
	{#if url}
		<div class="flow">
			<Console {url} />
			<Tools />
		</div>
		<div class="flow">
			<LiveEvents {url} />
			<Website />
		</div>
	{:else}
		<Panel><Note>{text.unavailable}</Note></Panel>
		<div class="flow">
			<Tools />
			<Website />
		</div>
	{/if}
</Page>
