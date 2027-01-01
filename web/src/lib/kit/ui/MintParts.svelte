<script lang="ts">
	/** Signs the transactions that make unique tokens, one after the other, and shows who
	 * has theirs. */
	import { beforeNavigate } from '$app/navigation';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { formatInteger, nameOf } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { changedSince, type Receiver } from '#lib/nameService.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import Execute from '#lib/ui/Execute.svelte';
	import Note from '#lib/ui/Note.svelte';
	import { here } from '#lib/view.ts';
	import { ABIS } from '../contracts.ts';
	import { batchesOf } from '../list.ts';
	import * as common from '../texts/common.ts';
	import { fill } from '../texts/fill.ts';
	import * as unique from '../texts/unique.ts';
	import { mintCall, MOST_AT_ONCE, type Collection } from '../tokens.ts';
	import Included from './Included.svelte';
	import Result from './Result.svelte';
	import Section from './Section.svelte';

	export interface Person extends Receiver {
		uri: string;
	}

	interface Props {
		collection: Collection;
		people: Person[];
		/** Number that the first one gets. */
		first: bigint;
		/** Leaves before anything was sent. */
		onclose: () => void;
		/** Runs once the first transaction is on its way. */
		onstarted: () => void;
	}

	let { collection, people, first, onclose, onstarted }: Props = $props();

	const SEEN = 3;
	const text = $derived(pick(unique).make);
	const batches = $derived(batchesOf(people));

	let made = $state(0);
	let sent = $state.raw<string>();
	/** The last transaction, which stays on the page. */
	let last = $state.raw<string>();
	let failed = $state(false);
	let reviewing = $state(true);
	let open = $state(false);

	const part = $derived(made / MOST_AT_ONCE);
	const batch = $derived(batches[part] ?? []);
	const done = $derived(made === people.length);
	const started = $derived(!!last);

	beforeNavigate((navigation) => {
		if (!started || done) return;
		// For a closed tab, the browser asks in its own words
		if (navigation.type === 'leave' || !confirm(text.leave)) navigation.cancel();
	});

	async function onsent(id: string) {
		sent = last = id;
		failed = reviewing = open = false;
		onstarted();
	}

	function included(refused: boolean) {
		if (refused) failed = true;
		else made += batch.length;
		sent = undefined;
	}

	const number = (i: number) => `#${first + BigInt(i)}`;
	const personName = (person: Person) => person.name ?? nameOf(person.address);
</script>

{#if done}
	<Result kind="good" title={made === 1 ? text.doneOne : fill(text.done, formatInteger(made))}>
		<p>{text.doneText}</p>
		{#snippet actions()}
			<a class="button fit" href="{here('/tokens/collection')}?a={collection.address}">{text.toCollection}</a>
		{/snippet}
	</Result>
{:else if started}
	<section>
		<p class="muted">{collection.name}</p>
		<h2 class="title" role="status">
			{sent
				? batch.length === 1
					? text.makingOne
					: fill(text.making, batch.length)
				: failed
					? pick(common).fail.title
					: fill(text.stopped, made, people.length)}
		</h2>
		{#if batches.length > 1}
			{#if sent || failed}<p class="numeric">{fill(text.stopped, made, people.length)}</p>{/if}
			<meter max={people.length} value={made} aria-label={fill(text.stopped, made, people.length)}></meter>
		{/if}
	</section>
{/if}
{#if last}{#key last}<Included id={last} onincluded={included} />{/key}{/if}
{#if started && !done}
	{#if !sent}
		{#if failed}<p class="muted">{pick(common).fail.nothing}</p>{/if}
		<button class="button fit" type="button" onclick={() => (reviewing = true)}>
			{batches.length > 1 ? fill(text.next, part + 1, batches.length) : pick(common).fail.again}
		</button>
	{/if}
	{#if batches.length > 1}
		<Note>{text.stay}</Note>
		{#each [{ title: text.got, from: 0, to: made }, { title: text.missing, from: made, to: people.length }] as list (list.title)}
			{#if list.to > list.from}
				<Section title={list.title} rows>
					{#each people.slice(list.from, list.to) as person, i (list.from + i)}
						<p class="line" data-made={list.from < made}>
							<span>{personName(person)}</span>
							<span class="numeric muted">{number(list.from + i)}</span>
						</p>
					{/each}
				</Section>
			{/if}
		{/each}
	{:else if sent}
		<Note>{pick(common).wait.close}</Note>
	{/if}
{/if}

{#if reviewing && !done}
	<Execute
		title={people.length === 1 ? text.reviewOne : fill(text.reviewMany, people.length)}
		submit={text.now}
		steps={[mintCall(collection.address, batch)]}
		abi={ABIS.KisiCollection}
		final={text.final}
		check={() => changedSince(batch)}
		stay
		onclose={() => {
			reviewing = false;
			if (!started) onclose();
		}}
		{onsent}
	>
		{#if batches.length > 1}
			<Note>
				<span data-testid="parts">{fill(text.parts, batches.length)}</span>
				<b>{fill(text.part, part + 1, batches.length)}</b>
			</Note>
		{/if}
		<div class="payees">
			{#each open ? batch : batch.slice(0, SEEN) as person, i (made + i)}
				<div class="payee">
					<p><b>{personName(person)}</b><b class="numeric">{number(made + i)}</b></p>
					<AddressText address={person.address} />
					{#if person.uri}<p class="mono small muted">{person.uri}</p>{/if}
				</div>
			{/each}
			{#if !open && batch.length > SEEN}
				<button class="link" type="button" onclick={() => (open = true)}>
					{fill(text.seeAll, batch.length - SEEN)}
				</button>
			{/if}
		</div>
		{#if people.length > 1 && batches.length === 1}<p class="small muted">{text.together}</p>{/if}
	</Execute>
{/if}

<style>
	h2 {
		overflow-wrap: anywhere;
	}

	meter {
		display: block;
		width: 100%;
		height: 8px;
		margin-top: 6px;
	}

	.line {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
		min-height: 36px;
		overflow-wrap: anywhere;
	}

	.payees {
		padding: 0 14px;
		border-radius: 12px;
		background: var(--panel);
		box-shadow: inset 0 0 0 1px var(--rim);
	}

	.payees > * + * {
		border-top: 1px solid var(--line);
	}

	.payee {
		padding: 12px 0;
		overflow-wrap: anywhere;
	}

	.payee > p:first-child {
		display: flex;
		justify-content: space-between;
		gap: 16px;
		margin-bottom: 4px;
	}

	.link {
		min-height: 44px;
		color: var(--accent);
		font-size: 14px;
		font-weight: 500;
	}

	a.button {
		text-decoration: none;
	}

	:global(.desktop) .button.fit {
		align-self: flex-start;
	}
</style>
