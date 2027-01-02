<script lang="ts">
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import Facts from '#lib/desktop/Facts.svelte';
	import Panel from '#lib/desktop/Panel.svelte';
	import { findTransaction } from '#lib/explorer.svelte.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import HiddenState from '#lib/ui/details/HiddenState.svelte';
	import TransactionEvents from '#lib/ui/details/TransactionEvents.svelte';
	import TransactionFacts from '#lib/ui/details/TransactionFacts.svelte';
	import TransactionFailure from '#lib/ui/details/TransactionFailure.svelte';
	import TransactionFees from '#lib/ui/details/TransactionFees.svelte';
	import TransactionProgress from '#lib/ui/details/TransactionProgress.svelte';
	import TransactionMany from '#lib/ui/details/TransactionMany.svelte';
	import TransactionSteps from '#lib/ui/details/TransactionSteps.svelte';
	import TransactionTargets from '#lib/ui/details/TransactionTargets.svelte';
	import TransactionTechnical from '#lib/ui/details/TransactionTechnical.svelte';
	import TransactionTitle from '#lib/ui/details/TransactionTitle.svelte';
	import TransactionTokens from '#lib/ui/details/TransactionTokens.svelte';
	import ExplorerLink from '#lib/ui/ExplorerLink.svelte';
	import FunctionCall from '#lib/ui/FunctionCall.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import SessionFacts from '#lib/ui/SessionFacts.svelte';
	import { here } from '#lib/view.ts';

	const id = $derived(page.url.searchParams.get('id') ?? '');
	const found = findTransaction(() => id);
	const tx = $derived(found.tx);
	const details = $derived(found.details);
</script>

<Page title={t().transaction.title} back={here('/explore/transactions')} wide>
	{#if tx}
		<div class="columns keep">
			<div class="stacked">
				<Panel>
					<div class="top">
						<TransactionTitle {tx} />
						<TransactionProgress {tx} columns={26} />
						{#if tx.kind === 'create' && tx.to && !tx.failed}
							<div><a class="button fit" href="{here('/contracts/use')}?a={tx.to}">{t().contracts.use}</a></div>
						{/if}
					</div>
				</Panel>
				{#if tx.failed}<TransactionFailure {details} />{/if}
				{#if details?.selector}
					<section class="panel call"><FunctionCall tx={details} /></section>
				{/if}
				{#if tx.permissions}
					<Panel title={t().transaction.permissions}>
						<Facts><SessionFacts permissions={tx.permissions} /></Facts>
					</Panel>
				{/if}
				{#if tx.steps.length > 0}
					<Panel title={t().transaction.steps}><Facts><TransactionSteps {tx} /></Facts></Panel>
				{/if}
				{#if tx.dispersed}
					<Panel title={t().transaction.recipients}><Facts><TransactionMany {tx} /></Facts></Panel>
				{/if}
				{#if tx.tokens.length > 0 || tx.moreTokens}
					<Panel title={t().transaction.tokens}><Facts><TransactionTokens {tx} /></Facts></Panel>
				{/if}
				{#if tx.targets.length > 1}
					<Panel title={t().stake.validators}><Facts><TransactionTargets {tx} /></Facts></Panel>
				{/if}
				<Panel title={t().transaction.fee}><Facts><TransactionFees {tx} {details} /></Facts></Panel>
			</div>
			<div class="stacked">
				<Panel title={t().transaction.details}><Facts><TransactionFacts {tx} {details} /></Facts></Panel>
				{#if details?.logs.length}
					<Panel title={t().transaction.events}><Facts><TransactionEvents {details} /></Facts></Panel>
				{/if}
				{#if details}
					<Panel title={t().about.technical}><Facts><TransactionTechnical {details} /></Facts></Panel>
				{/if}
				{#if details || tx.height !== null}
					<Panel>
						<div class="notes">
							{#if tx.height !== null}<Note icon="check">{t().transaction.finality}</Note>{/if}
							{#if details && !details.inSession}
								<Note icon="key">
									{details.publicKey ? t().transaction.keyNote : t().transaction.signatureNote}
								</Note>
							{/if}
							{#if tx.height !== null}<ExplorerLink path="/tx/{tx.id}" />{/if}
						</div>
					</Panel>
				{/if}
			</div>
		</div>
	{:else if tx === null}
		<HiddenState {id} />
		<ExplorerLink path="/tx/{encodeURIComponent(id)}" />
	{:else if app.status?.syncing}
		<p class="muted">{t().home.catchingUp}</p>
	{/if}
</Page>

<style>
	.top {
		display: flex;
		flex-direction: column;
		gap: 18px;
	}

	.notes {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 14px;
	}

	/* It has a box of its own on phones */
	.call :global(h2) {
		color: var(--text);
		font-size: 16px;
	}

	.call :global(.rows) {
		padding: 0;
		border-radius: 0;
		font-size: 14px;
	}
</style>
