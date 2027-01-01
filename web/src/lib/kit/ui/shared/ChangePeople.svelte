<script lang="ts">
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { formatDay, nameOf } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { ABIS } from '#lib/kit/contracts.ts';
	import { oneWallet } from '#lib/kit/own.svelte.ts';
	import { ownersCall, proposeCall, proposedIn } from '#lib/kit/shared.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import * as texts from '#lib/kit/texts/shared.ts';
	import { changedSince } from '#lib/nameService.ts';
	import type { Call } from '#lib/node/types.ts';
	import Execute from '#lib/ui/Execute.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import { here } from '#lib/view.ts';
	import KitGate from '../KitGate.svelte';
	import Split from '../Split.svelte';
	import Waiting from '../Waiting.svelte';
	import Warning from '../Warning.svelte';
	import NewPeople from './NewPeople.svelte';
	import PeopleRule, { type Member } from './PeopleRule.svelte';
	import Proposed from './Proposed.svelte';

	const DAYS = 7;
	const text = $derived(pick(texts));
	const address = page.url.searchParams.get('w') ?? '';
	const found = oneWallet(() => address);
	const wallet = $derived(found.value);

	let people = $state.raw<Member[]>([]);
	let threshold = $state(0);
	let ok = $state(false);
	let started = $state(false);
	let reviewing = $state.raw<Call>();
	let sent = $state('');
	let id = $state<bigint>();

	// Only once, or a new block would undo what the user has done
	$effect(() => {
		if (!wallet || started) return;
		people = wallet.owners.map((address) => ({ address }));
		threshold = wallet.threshold;
		started = true;
	});

	const addresses = $derived(people.map(({ address }) => address));
	const isDifferent = $derived(
		!!wallet &&
			(threshold !== wallet.threshold ||
				addresses.length !== wallet.owners.length ||
				addresses.some((address) => !wallet.owners.includes(address)))
	);
	const others = $derived(wallet?.proposals.filter(({ state }) => state === 'open' || state === 'ready').length ?? 0);
	const until = $derived(formatDay(app.now + DAYS * 86_400, app.now));

	async function review(event: SubmitEvent) {
		event.preventDefault();
		reviewing = proposeCall(address, [await ownersCall(address, addresses, threshold)], DAYS);
	}
</script>

{#snippet ends()}
	{#if others > 0}
		<Warning title={fill(text.people.endsTitle, others)}><p>{text.people.endsText}</p></Warning>
	{/if}
{/snippet}
{#snippet side()}
	{#if wallet}<Note>{fill(text.people.agree, wallet.threshold, wallet.owners.length)}</Note>{/if}
{/snippet}

<Page title={text.people.title} back="{here('/shared/wallet')}?w={address}" wide>
	<KitGate>
		{#if id !== undefined && wallet}
			<Proposed {wallet} {id} title={text.people.done} {until} />
		{:else if sent}
			<Waiting
				id={sent}
				title={text.people.title}
				note={nameOf(address)}
				ondone={(tx) => (id = proposedIn(tx))}
				onagain={() => (sent = '')}
			/>
		{:else if wallet && started}
			<Split {side}>
				<form class="stack" onsubmit={review}>
					<p class="muted">{text.people.text}</p>
					<PeopleRule bind:people bind:threshold bind:ok before={wallet.owners} wallet={address} />
					{#if isDifferent}{@render ends()}{:else}<p class="small muted">{text.people.same}</p>{/if}
					<button class="button fit" disabled={!ok || !isDifferent}>{t().send.review}</button>
				</form>
			</Split>
		{/if}
	</KitGate>
</Page>

{#if reviewing && wallet && !sent}
	<Execute
		title={text.people.review}
		submit={text.propose.now}
		steps={[reviewing]}
		abi={ABIS.SharedWallet}
		stay
		check={() => changedSince(people)}
		onclose={() => (reviewing = undefined)}
		onsent={async (tx) => {
			sent = tx;
		}}
	>
		<Group>
			<NewPeople before={wallet.owners} after={addresses} names={people} />
			<Fact label={text.people.newRule}>{fill(text.list.ruleShort, threshold, people.length)}</Fact>
		</Group>
		<Note>{text.list.reviewCheck}</Note>
		{@render ends()}
	</Execute>
{/if}

<style>
	:global(.desktop) form > .button {
		align-self: flex-start;
	}
</style>
