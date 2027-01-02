<script lang="ts">
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import { findTransaction } from '#lib/explorer.svelte.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { here } from '#lib/view.ts';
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
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import SessionFacts from '#lib/ui/SessionFacts.svelte';

	const id = $derived(page.url.searchParams.get('id') ?? '');
	const found = findTransaction(() => id);
	const tx = $derived(found.tx);
	const details = $derived(found.details);
	const isOwn = $derived(tx?.from === app.address || tx?.to === app.address);
</script>

<Page title={t().transaction.title} back={here('')} tab={isOwn ? 'home' : 'explore'}>
	{#if tx}
		<TransactionTitle {tx} />
		{#if tx.failed}<TransactionFailure {details} />{/if}
		<section class="card stack"><TransactionProgress {tx} /></section>
		{#if tx.kind === 'create' && tx.to && !tx.failed}
			<a class="button" href="{here('/contracts/use')}?a={tx.to}">{t().contracts.use}</a>
		{/if}
		{#if details?.selector}<FunctionCall tx={details} />{/if}
		{#if tx.permissions}
			<Group title={t().transaction.permissions}><SessionFacts permissions={tx.permissions} /></Group>
		{/if}
		{#if tx.steps.length > 0}
			<Group title={t().transaction.steps}><TransactionSteps {tx} /></Group>
		{/if}
		{#if tx.dispersed}
			<Group title={t().transaction.recipients}><TransactionMany {tx} /></Group>
		{/if}
		{#if tx.tokens.length > 0 || tx.moreTokens}
			<Group title={t().transaction.tokens}><TransactionTokens {tx} /></Group>
		{/if}
		{#if tx.targets.length > 1}
			<Group title={t().stake.validators}><TransactionTargets {tx} /></Group>
		{/if}
		<Group title={t().transaction.details}><TransactionFacts {tx} {details} /></Group>
		<Group title={t().transaction.fee}><TransactionFees {tx} {details} /></Group>
		{#if details?.logs.length}
			<Group title={t().transaction.events}><TransactionEvents {details} /></Group>
		{/if}
		{#if details}
			<Group title={t().about.technical}><TransactionTechnical {details} /></Group>
			{#if !details.inSession}
				<p class="small muted">
					{details.publicKey ? t().transaction.keyNote : t().transaction.signatureNote}
				</p>
			{/if}
		{/if}
		{#if tx.height !== null}
			<Note icon="check">{t().transaction.finality}</Note>
			<ExplorerLink path="/tx/{tx.id}" />
		{/if}
	{:else if tx === null}
		<HiddenState {id} />
		<ExplorerLink path="/tx/{encodeURIComponent(id)}" />
	{:else if app.status?.syncing}
		<p class="muted">{t().home.catchingUp}</p>
	{/if}
</Page>
