<script lang="ts">
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import { formatInteger } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { BlockDetails } from '#lib/node/types.ts';
	import { here } from '#lib/view.ts';
	import BlockCapacity from '#lib/ui/details/BlockCapacity.svelte';
	import BlockFees from '#lib/ui/details/BlockFees.svelte';
	import BlockProof from '#lib/ui/details/BlockProof.svelte';
	import BlockSigners from '#lib/ui/details/BlockSigners.svelte';
	import BlockSteps from '#lib/ui/details/BlockSteps.svelte';
	import BlockSummary from '#lib/ui/details/BlockSummary.svelte';
	import ExplorerLink from '#lib/ui/ExplorerLink.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Page from '#lib/ui/Page.svelte';
	import TransferRow from '#lib/ui/TransferRow.svelte';

	const PAGE = 10;

	const height = $derived(Number(page.url.searchParams.get('n')) || 0);
	const status = $derived(app.status);
	let block = $state.raw<BlockDetails | null>();
	let limit = $state(PAGE);

	$effect(() => {
		limit = PAGE;
		app.call('block', height).then((found) => (block = found), () => (block = null));
	});
</script>

{#snippet actions()}<BlockSteps {height} />{/snippet}

<Page
	title={t().block.title(formatInteger(height))}
	back={here('/explore')}
	tab="explore"
	{actions}
>
	{#if block && status}
		<Group title={t().block.summary}><BlockSummary {block} /></Group>
		<Group title={t().block.capacity}><BlockCapacity {block} {status} /></Group>
		<Group title={t().transaction.fee}><BlockFees {block} {status} /></Group>
		<Group title={t().explore.transactions(block.transactions.length)}>
			{#each block.transactions.slice(0, limit) as tx (tx.id)}
				<TransferRow {tx} />
			{/each}
		</Group>
		{#if block.transactions.length > limit}
			<button class="button quiet" type="button" onclick={() => (limit = Infinity)}>
				{t().explore.more}
			</button>
		{/if}
		{#if block.signers.length > 0}
			<Group title={t().block.signers}><BlockSigners {block} /></Group>
		{/if}
		<Group title={t().block.proof}><BlockProof {block} /></Group>
		<p class="small muted">{t().block.proofNote}</p>
		<ExplorerLink path="/block/{height}" />
	{:else if block === null}
		<p class="muted">{t().block.gone}</p>
		<ExplorerLink path="/block/{height}" />
	{/if}
</Page>
