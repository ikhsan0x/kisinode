<script lang="ts">
	import { pick } from '#lib/desktop/texts/index.ts';
	import { formatDay } from '#lib/format.ts';
	import { app } from '#lib/app.svelte.ts';
	import { lineOf, waitsForUser } from '#lib/kit/own.svelte.ts';
	import type { Proposal, SharedWallet } from '#lib/kit/shared.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import * as texts from '#lib/kit/texts/shared.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import { here } from '#lib/view.ts';
	import Tag from '../Tag.svelte';

	let { wallet, proposal }: { wallet: SharedWallet; proposal: Proposal } = $props();

	const text = $derived(pick(texts).list);
	const open = $derived(proposal.state === 'open' || proposal.state === 'ready');
	const mine = $derived(wallet.owners.includes(app.address) && waitsForUser(proposal));
	const noteOf = (pays: boolean) => {
		if (proposal.state === 'executed') return pays ? text.paid : pick(texts).proposal.doneTitle;
		if (!open) return text.ended;
		const until = fill(text.until, formatDay(proposal.deadline, app.now));
		return `${fill(text.agreed, proposal.approved.length, wallet.threshold)}, ${until.toLowerCase()}`;
	};
</script>

<a href="{here('/shared/proposal')}?w={wallet.address}&id={proposal.id}" data-proposal={proposal.id}>
	<span class="muted"><Icon name={open ? 'clock' : proposal.state === 'executed' ? 'check' : 'close'} /></span>
	<span class="what">
		{#await lineOf(wallet.address, proposal) then { line, pays }}
			{line}<span class="small muted">{noteOf(pays)}</span>
		{/await}
	</span>
	{#if mine}<Tag kind="good" text={text.yourTurn} />{/if}
	<span class="muted"><Icon name="next" size={18} /></span>
</a>

<style>
	a {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 56px;
		padding: 6px 0;
		color: var(--text);
		text-decoration: none;
	}

	.what {
		flex: 1;
		min-width: 0;
		overflow-wrap: anywhere;
		font-weight: 500;
	}

	.what .small {
		display: block;
		font-weight: 400;
	}

	.muted {
		display: flex;
	}
</style>
