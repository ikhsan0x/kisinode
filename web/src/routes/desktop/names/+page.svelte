<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import Panel from '#lib/desktop/Panel.svelte';
	import WalletTabs from '#lib/desktop/WalletTabs.svelte';
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as texts from '#lib/desktop/texts/wallet.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { soonText } from '#lib/nameService.ts';
	import NameNotes from '#lib/ui/NameNotes.svelte';
	import NameSearch from '#lib/ui/NameSearch.svelte';
	import OwnNames from '#lib/ui/OwnNames.svelte';
	import Page from '#lib/ui/Page.svelte';
</script>

<Page title={pick(texts).title} wide>
	<WalletTabs />
	{#if app.status?.services}
		<div class="columns names">
			<Panel title={t().names.title}>
				<div class="stack">
					<p class="muted">{t().names.intro}</p>
					<NameSearch />
					<NameNotes />
				</div>
			</Panel>
			<Panel title={t().names.own}>
				<div class="stack"><OwnNames /></div>
			</Panel>
		</div>
	{:else if app.status}
		<Panel title={t().names.title}>
			<p role="status">{soonText()}</p>
		</Panel>
	{/if}
</Page>

<style>
	.names {
		--columns: repeat(2, minmax(0, 1fr));
		align-items: start;
	}
</style>
