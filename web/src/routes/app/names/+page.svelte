<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { soonText } from '#lib/nameService.ts';
	import NameNotes from '#lib/ui/NameNotes.svelte';
	import NameSearch from '#lib/ui/NameSearch.svelte';
	import OwnNames from '#lib/ui/OwnNames.svelte';
	import Page from '#lib/ui/Page.svelte';
	import { here } from '#lib/view.ts';
</script>

<Page title={t().names.title} back={here('/settings')}>
	<p class="muted">{t().names.intro}</p>
	{#if app.status?.services}
		<NameSearch />
		<section class="card stack">
			<h2 class="label">{t().names.own}</h2>
			<OwnNames />
		</section>
		<NameNotes />
	{:else if app.status}
		<p role="status">{soonText()}</p>
	{/if}
</Page>
