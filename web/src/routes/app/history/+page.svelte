<script lang="ts">
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import { formatDay } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionView } from '#lib/node/types.ts';
	import Choice from '#lib/ui/Choice.svelte';
	import ExplorerLink from '#lib/ui/ExplorerLink.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import TransactionRow from '#lib/ui/TransactionRow.svelte';

	const PAGE = 50;

	let filter = $state<'all' | 'in' | 'out'>('all');
	let limit = $state(PAGE);

	const matching = $derived(
		app.history.filter((tx) => {
			if (filter === 'in') return tx.to === app.address;
			return filter === 'all' || tx.from === app.address;
		})
	);
	const days = $derived.by(() => {
		const days: { name: string; transactions: TransactionView[] }[] = [];
		for (const tx of matching.slice(0, limit)) {
			const name = tx.time === null ? t().transaction.pending : formatDay(tx.time, app.now);
			if (days.at(-1)?.name !== name) days.push({ name, transactions: [] });
			days.at(-1)!.transactions.push(tx);
		}
		return days;
	});
</script>

<Page title={t().history.title} back={resolve('/app')}>
	<Choice
		label={t().history.title}
		value={filter}
		onchange={(value) => (filter = value)}
		options={[
			{ value: 'all', label: t().common.all },
			{ value: 'in', label: t().history.in },
			{ value: 'out', label: t().history.out }
		]}
	/>
	{#each days as { name, transactions } (name)}
		<Group title={name}>
			{#each transactions as tx (tx.id)}<TransactionRow {tx} dated />{/each}
		</Group>
	{:else}
		<p class="muted">{t().history.empty}</p>
	{/each}
	{#if matching.length > limit}
		<button class="button quiet" type="button" onclick={() => (limit += PAGE)}>
			{t().explore.more}
		</button>
	{/if}
	{#if app.status?.knownFrom}
		<Note>{t().history.knownFrom(formatDay(app.status.knownFrom, app.now))}</Note>
		<ExplorerLink path="/address/{app.address}" />
	{/if}
</Page>
