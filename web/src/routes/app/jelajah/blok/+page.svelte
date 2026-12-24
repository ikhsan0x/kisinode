<script lang="ts">
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import BlockRow from '#lib/ui/BlockRow.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Page from '#lib/ui/Page.svelte';

	const PAGE = 25;
	let limit = $state(PAGE);
	const found = latest(() => app.call('blocks', Number.MAX_SAFE_INTEGER, limit));
</script>

<Page title={t().explore.latestBlocks} back={resolve('/app/jelajah')} tab="explore">
	{#if found.value?.length}
		<Group>
			{#each found.value as block (block.height)}
				<BlockRow {block} />
			{/each}
		</Group>
		{#if found.value.length === limit}
			<button class="button quiet" type="button" onclick={() => (limit += PAGE)}>
				{t().explore.more}
			</button>
		{:else}
			<p class="small muted">{t().explore.onlyRecent}</p>
		{/if}
	{:else if found.value}
		<p class="muted">{t().explore.empty}</p>
	{/if}
</Page>
