<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import ExploreTabs from '#lib/desktop/explorer/ExploreTabs.svelte';
	import Panel from '#lib/desktop/Panel.svelte';
	import * as texts from '#lib/desktop/texts/explorer.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import TransactionTable from '#lib/desktop/TransactionTable.svelte';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { kisiscan } from '#lib/kisiscan.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import Page from '#lib/ui/Page.svelte';

	const PAGE = 25;
	let limit = $state(PAGE);

	const text = $derived(pick(texts));
	const found = latest(() => app.call('transactions', undefined, limit), { timed: false });
</script>

{#snippet history()}
	{#if kisiscan.site}
		<a class="link" href="{kisiscan.site}/txs" target="_blank" rel="noreferrer">{text.history}</a>
	{/if}
{/snippet}

<Page title={text.title} wide>
	<ExploreTabs />
	<Panel title={text.transactions} aside={history}>
		{#if found.value?.length}
			<TransactionTable transactions={found.value} />
			{#if found.value.length === limit}
				<button class="button quiet fit small more" type="button" onclick={() => (limit += PAGE)}>
					{t().explore.more}
				</button>
			{:else}
				<p class="small muted more">{t().explore.onlyRecent}</p>
			{/if}
		{:else if found.value}
			<p class="muted">{t().explore.empty}</p>
		{/if}
	</Panel>
</Page>

<style>
	.more {
		margin-top: 14px;
	}
</style>
