<script lang="ts">
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import Facts from '#lib/desktop/Facts.svelte';
	import Panel from '#lib/desktop/Panel.svelte';
	import TransactionTable from '#lib/desktop/TransactionTable.svelte';
	import { formatInteger } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import BlockCapacity from '#lib/ui/details/BlockCapacity.svelte';
	import BlockFees from '#lib/ui/details/BlockFees.svelte';
	import BlockProof from '#lib/ui/details/BlockProof.svelte';
	import BlockSigners from '#lib/ui/details/BlockSigners.svelte';
	import BlockSteps from '#lib/ui/details/BlockSteps.svelte';
	import BlockSummary from '#lib/ui/details/BlockSummary.svelte';
	import ExplorerLink from '#lib/ui/ExplorerLink.svelte';
	import Page from '#lib/ui/Page.svelte';
	import { here } from '#lib/view.ts';

	const PAGE = 25;

	const height = $derived(Number(page.url.searchParams.get('n')) || 0);
	const status = $derived(app.status);
	const found = latest(() => app.call('block', height).catch(() => null), { timed: false });
	const block = $derived(found.value);
	/** The block whose transactions are all shown. */
	let opened = $state<number>();
	const limit = $derived(opened === height ? Infinity : PAGE);
</script>

{#snippet steps()}<span class="steps"><BlockSteps {height} /></span>{/snippet}

<Page title={t().block.title(formatInteger(height))} back={here('/explore')} wide>
	{#if block && status}
		<div class="columns keep">
			<Panel title={t().block.summary} aside={steps}><Facts><BlockSummary {block} /></Facts></Panel>
			<div class="stacked">
				<Panel title={t().block.capacity}><Facts><BlockCapacity {block} {status} /></Facts></Panel>
				<Panel title={t().transaction.fee}><Facts><BlockFees {block} {status} /></Facts></Panel>
			</div>
		</div>
		<Panel title={t().explore.transactions(block.transactions.length)}>
			<TransactionTable transactions={block.transactions.slice(0, limit)} inBlock />
			{#if block.transactions.length > limit}
				<button class="button quiet fit small more" type="button" onclick={() => (opened = height)}>
					{t().explore.more}
				</button>
			{/if}
		</Panel>
		<div class="columns keep">
			<Panel title={t().block.proof}><Facts><BlockProof {block} /></Facts></Panel>
			<div class="stacked">
				{#if block.signers.length > 0}
					<Panel title={t().block.signers}><Facts><BlockSigners {block} /></Facts></Panel>
				{/if}
				<Panel>
					<div class="note">
						<p class="muted">{t().block.proofNote}</p>
						<ExplorerLink path="/block/{height}" />
					</div>
				</Panel>
			</div>
		</div>
	{:else if block === null}
		<p class="muted">{t().block.gone}</p>
		<div><ExplorerLink path="/block/{height}" /></div>
	{/if}
</Page>

<style>
	.steps {
		display: flex;
		margin: -10px -12px -10px 0;
	}

	.note {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 14px;
		font-size: 14px;
	}

	.more {
		margin-top: 14px;
	}
</style>
