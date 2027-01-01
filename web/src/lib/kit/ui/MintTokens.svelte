<script lang="ts">
	/** Makes unique tokens in a collection: one, or one for everybody of a list. */
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { readReceiver } from '#lib/contacts.ts';
	import { formatInteger, nameOf, shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import type { Receiver } from '#lib/nameService.ts';
	import Choice from '#lib/ui/Choice.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Note from '#lib/ui/Note.svelte';
	import { isDesktop } from '#lib/view.ts';
	import { feeProblem, type Poor } from '../check.ts';
	import { ABIS } from '../contracts.ts';
	import { batchesOf, linkProblem, splitList } from '../list.ts';
	import { fill } from '../texts/fill.ts';
	import * as unique from '../texts/unique.ts';
	import { collectionAt, isFromFactory, LONGEST_LINK, mintCall, type Collection } from '../tokens.ts';
	import { canHold } from '../unique.ts';
	import Field from './Field.svelte';
	import FormPanel from './FormPanel.svelte';
	import MintParts, { type Person } from './MintParts.svelte';
	import PersonField from './PersonField.svelte';
	import PoorWarning from './PoorWarning.svelte';
	import Section from './Section.svelte';
	import Split from './Split.svelte';
	import TokensPage from './TokensPage.svelte';
	import Warning from './Warning.svelte';

	let { address }: { address: string } = $props();

	const text = $derived(pick(unique).make);
	const found = latest(
		async () => {
			if (!(await isFromFactory(address).catch(() => false))) return null;
			const collection = await collectionAt(address);
			return collection.owner === app.address ? collection : null;
		},
		{ timed: false }
	);

	let mode = $state<'one' | 'list'>('one');
	let receiver = $state.raw<Receiver>();
	let uri = $state('');
	let typed = $state('');
	let checked = $state.raw<{ typed: string; people: Person[]; errors: [number, string][] }>();
	let review = $state.raw<{ collection: Collection; people: Person[] }>();
	let started = $state(false);
	let poor = $state.raw<Poor | null>(null);
	let failure = $state('');

	const linkError = (uri: string) => {
		const problem = linkProblem(uri);
		return problem === 'space' ? text.errLink : problem ? fill(text.errLong, LONGEST_LINK) : undefined;
	};

	/** Reads every line of the list, and what is wrong with it. */
	async function readList(typed: string) {
		const people: Person[] = [];
		const errors: [number, string][] = [];
		for (const line of splitList(typed)) {
			const person = await readReceiver(line.typed).catch(() => null);
			const problem = !person
				? fill(text.nobody, line.typed)
				: (linkError(line.uri) ??
					((await canHold(address, person))
						? undefined
						: fill(pick(unique).unique.cannot, shortAddress(person.address))));
			if (problem) errors.push([line.number, problem]);
			else people.push({ ...person!, uri: line.uri });
		}
		return { typed, people, errors };
	}

	$effect(() => {
		const list = typed;
		// Not for every key that is typed
		const timer = setTimeout(async () => {
			const result = await readList(list);
			if (list === typed) checked = result;
		}, 400);
		return () => clearTimeout(timer);
	});

	const list = $derived(checked?.typed === typed ? checked : undefined);
	const left = $derived(found.value ? found.value.maxSupply - found.value.minted : 0n);
	const people: Person[] = $derived(
		mode === 'one'
			? receiver && !linkProblem(uri.trim())
				? [{ ...receiver, uri: uri.trim() }]
				: []
			: list && list.errors.length === 0
				? list.people
				: []
	);
	const soldOut = $derived(BigInt(people.length) > left);
	const ready = $derived(people.length > 0 && !soldOut && !!app.status && !app.status.syncing);
	/** Who gets more than one. */
	const twice = $derived.by(() => {
		const counts = new Map<string, number>();
		for (const { address } of list?.people ?? []) counts.set(address, (counts.get(address) ?? 0) + 1);
		return [...counts].filter(([, count]) => count > 1);
	});
	const changeable = $derived(mode === 'one' && uri.trim() !== '' && !uri.trim().startsWith('ipfs://'));

	async function check() {
		if (!ready) return;
		failure = '';
		poor = null;
		try {
			const batch = batchesOf(people)[0];
			poor = await feeProblem([mintCall(address, batch)], ABIS.KisiCollection);
			if (!poor) review = { collection: found.value!, people };
		} catch (error) {
			failure = (error as Error).message;
		}
	}
</script>

<TokensPage title={text.title} back="/tokens/collections" wide={!started}>
	{#if review}
		<MintParts
			collection={review.collection}
			people={review.people}
			first={review.collection.minted + 1n}
			onclose={() => (review = undefined)}
			onstarted={() => (started = true)}
		/>
	{/if}
	{#if found.value && !started}
		{const { name, maxSupply } = $derived(found.value)}
		<Split>
			<FormPanel onsubmit={check}>
				<Choice
					label={text.title}
					value={mode}
					onchange={(value) => (mode = value)}
					options={[
						{ value: 'one', label: text.one },
						{ value: 'list', label: text.list }
					]}
				/>
				{#if mode === 'one'}
					<PersonField label={text.for} bind:receiver />
					<Field label={text.link} mono hint={text.linkHint} bind:value={uri} error={linkError(uri.trim())} />
					{#if changeable}<Note>{text.linkWarn}</Note>{/if}
				{:else}
					<p class="muted">{text.listText}</p>
					<Field
						label={text.listLabel}
						lines={7}
						mono
						placeholder={'Dewi Lestari, ipfs://bafybeig7x2/1.pdf\nlaila.kisi, ipfs://bafybeig7x2/2.pdf'}
						bind:value={typed}
					/>
					{#if list?.errors.length}
						<div class="error" role="alert">
							<p><b>{fill(text.errCount, list.errors.length)}</b></p>
							{#each list.errors as [line, problem] (line)}
								<p class="small"><b>{fill(text.line, line)}:</b> {problem}</p>
							{/each}
						</div>
					{/if}
					{#each twice as [person, count] (person)}
						<Note>{fill(text.twice, nameOf(person), count)}</Note>
					{/each}
					{#if list && soldOut}
						<p class="error" role="alert">{fill(text.soldOut, formatInteger(String(left)), people.length)}</p>
					{/if}
				{/if}
				<Warning title={text.before}><p>{text.forever}</p></Warning>
				{#if failure}<p class="error" role="alert">{failure}</p>{/if}
				{#if poor}<PoorWarning {poor} />{/if}
				<button class="button fit" disabled={!ready}>{t().send.review}</button>
			</FormPanel>
			{#snippet side()}
				{#if isDesktop()}
					<Section title={name} rows>
						<Fact label={pick(unique).collection.most}>{formatInteger(String(maxSupply))}</Fact>
						<Fact label={text.left}>{formatInteger(String(left))}</Fact>
					</Section>
					<Note>{text.linkWarn}</Note>
				{/if}
			{/snippet}
		</Split>
	{:else if found.value === null && !started}
		<p class="muted" role="status">{pick(unique).collection.notFound}</p>
	{/if}
</TokensPage>

<style>
	:global(.desktop) .button.fit {
		align-self: flex-start;
	}
</style>
