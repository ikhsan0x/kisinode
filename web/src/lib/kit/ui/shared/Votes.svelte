<script lang="ts">
	/** Who has agreed. That comes from the own node. The times come from a server. */
	import { pick } from '#lib/desktop/texts/index.ts';
	import { formatClock, formatDay } from '#lib/format.ts';
	import { app } from '#lib/app.svelte.ts';
	import type { Proposal, SharedWallet, Story } from '#lib/kit/shared.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import * as texts from '#lib/kit/texts/shared.ts';
	import Person from '../Person.svelte';
	import Section from '../Section.svelte';
	import Tag from '../Tag.svelte';

	let { wallet, proposal, story }: { wallet: SharedWallet; proposal: Proposal; story?: Story } = $props();

	const text = $derived(pick(texts));
	const count = $derived(proposal.approved.length);

	function noteOf(owner: string): string {
		const time = story?.approved.get(owner);
		if (!time || !proposal.approved.includes(owner)) return ' ';
		const when = `${formatDay(time, app.now)} ${formatClock(time)}`;
		return owner === proposal.by ? `${text.proposal.proposed}, ${when}` : when;
	}
</script>

{#snippet agreed()}
	<span class="small muted numeric" data-testid="agreed">{fill(text.list.agreed, count, wallet.threshold)}</span>
{/snippet}

<div>
	<Section title={text.proposal.who} aside={agreed} rows>
		<div class="seats" aria-hidden="true">
			{#each { length: wallet.threshold }, i (i)}<i class={{ on: i < count }}></i>{/each}
		</div>
		{#each wallet.owners as owner (owner)}
			{@render vote(owner, proposal.approved.includes(owner))}
		{/each}
	</Section>
</div>

{#snippet vote(owner: string, yes: boolean)}
	{#snippet end()}
		<Tag text={yes ? text.proposal.yes : text.proposal.notYet} kind={yes ? 'good' : undefined} />
	{/snippet}
	<Person address={owner} note={noteOf(owner)} {end} />
{/snippet}

<style>
	.seats {
		display: flex;
		gap: 6px;
		padding: 12px 0;
	}

	i {
		flex: 1;
		max-width: 64px;
		height: 8px;
		border-radius: 4px;
		background: var(--cell);
		box-shadow: inset 0 0 0 1.5px var(--edge);
	}

	.on {
		background: var(--bar);
		box-shadow: none;
	}
</style>
