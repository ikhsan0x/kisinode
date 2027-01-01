<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { formatInteger, shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Receiver } from '#lib/nameService.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import Choice from '#lib/ui/Choice.svelte';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import Disclosure from '#lib/ui/Disclosure.svelte';
	import Execute from '#lib/ui/Execute.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import { here, isDesktop } from '#lib/view.ts';
	import { readCount } from '../amount.ts';
	import { feeProblem, type Poor } from '../check.ts';
	import { ABIS } from '../contracts.ts';
	import { linkProblem } from '../list.ts';
	import { fill } from '../texts/fill.ts';
	import * as tokens from '../texts/tokens.ts';
	import * as unique from '../texts/unique.ts';
	import {
		collectionAt,
		isGoodName,
		isGoodSymbol,
		LONGEST_LINK,
		planCollection,
		type Collection,
		type NewCollection,
		type Planned
	} from '../tokens.ts';
	import Field from './Field.svelte';
	import FormPanel from './FormPanel.svelte';
	import PersonField from './PersonField.svelte';
	import PoorWarning from './PoorWarning.svelte';
	import Result from './Result.svelte';
	import Section from './Section.svelte';
	import Split from './Split.svelte';
	import TokensPage from './TokensPage.svelte';
	import Waiting from './Waiting.svelte';

	const text = $derived(pick(unique).collection);
	const token = $derived(pick(tokens).create);

	let name = $state('');
	let symbol = $state('');
	let most = $state('');
	let start = $state('');
	let who = $state<'me' | 'other'>('me');
	let other = $state.raw<Receiver>();

	let review = $state.raw<Planned & { collection: NewCollection; owner?: Receiver }>();
	let sent = $state.raw<{ id: string; address: string; name: string }>();
	let done = $state.raw<Collection>();
	let poor = $state.raw<Poor | null>(null);
	let failure = $state('');

	const maxSupply = $derived(readCount(most));
	const owner = $derived(who === 'me' ? app.address : other?.address);
	const errors = $derived({
		name: isGoodName(name) ? undefined : name.trim() ? token.errNameLong : text.errName,
		symbol: isGoodSymbol(symbol) ? undefined : token.errSymbol,
		most: maxSupply === null || maxSupply === 0n ? text.errMost : undefined,
		start: linkProblem(start.trim()) ? fill(text.errStart, LONGEST_LINK) : undefined
	});
	const ready = $derived(
		Object.values(errors).every((error) => !error) && !!owner && !!app.status && !app.status.syncing
	);
	const shownMost = $derived(maxSupply === null ? '–' : formatInteger(String(maxSupply)));
	const maker = (address: string) => (address === app.address ? token.onlyMe : shortAddress(address));

	async function check() {
		if (!ready) return;
		failure = '';
		poor = null;
		const receiver = who === 'other' ? other : undefined;
		const collection = { name, symbol, baseUri: start, maxSupply: maxSupply!, owner: owner! };
		try {
			const planned = await planCollection(collection);
			poor = await feeProblem([planned.call], ABIS.KisiFactory);
			if (!poor) review = { ...planned, collection, owner: receiver };
		} catch (error) {
			failure = (error as Error).message;
		}
	}

	async function onsent(id: string) {
		const { address, collection } = review!;
		const name = collection.name.trim();
		settings.saveContract({ address, name, abi: ABIS.KisiCollection });
		sent = { id, address, name };
		review = undefined;
	}

	async function included() {
		done = await collectionAt(sent!.address);
	}

	function again() {
		settings.removeContract(sent!.address);
		sent = undefined;
	}
</script>

<TokensPage title={text.create} back={sent && !done ? undefined : '/tokens/collections'} wide={!sent}>
	{#if sent && done}
		<Result kind="good" title={fill(text.done, done.name)}>
			<p>{text.doneText}</p>
			{#snippet actions()}
				<a class="button fit" href="{here('/tokens/make')}?a={done!.address}">{text.make}</a>
			{/snippet}
		</Result>
		<Section title={text.address}>
			<AddressText address={done.address} />
			<p class="small muted">{fill(token.addressNote, done.name)}</p>
			<CopyButton text={done.address} label={shortAddress(done.address)} />
		</Section>
	{:else if sent}
		<Waiting
			id={sent.id}
			title={fill(token.waiting, sent.name)}
			note={text.create}
			ondone={included}
			onagain={again}
		/>
	{:else}
		{#if !isDesktop()}<p class="muted">{pick(unique).unique.noneMadeText}</p>{/if}
		<Split>
			<FormPanel title={isDesktop() ? text.create : undefined} onsubmit={check}>
				<Field label={text.name} bind:value={name} error={errors.name} />
				<Field
					label={token.symbol}
					autocapitalize="characters"
					hint={token.symbolHint}
					bind:value={symbol}
					error={errors.symbol}
				/>
				<Field
					label={text.most}
					inputmode="numeric"
					hint={text.mostHint}
					bind:value={most}
					error={errors.most}
				/>
				<div class="more">
					<Disclosure label={token.more}>
						<div class="stack">
							<Field
								label={text.start}
								mono
								placeholder="https://sekolah.sch.id/xi/"
								hint={text.startHint}
								bind:value={start}
								error={errors.start}
							/>
							<div>
								<p class="label">{text.whoMakes}</p>
								<Choice
									label={text.whoMakes}
									value={who}
									onchange={(value) => (who = value)}
									options={[
										{ value: 'me', label: token.onlyMe },
										{ value: 'other', label: token.other }
									]}
								/>
							</div>
							{#if who === 'other'}<PersonField label={token.other} bind:receiver={other} />{/if}
							<p class="small muted">{token.otherHint}</p>
						</div>
					</Disclosure>
				</div>
				{#if failure}<p class="error" role="alert">{failure}</p>{/if}
				{#if poor}<PoorWarning {poor} />{/if}
				<button class="button fit" disabled={!ready}>{t().send.review}</button>
			</FormPanel>
			{#snippet side()}
				{#if isDesktop()}
					<Section title={token.get} rows>
						<Fact label={text.most}>{shownMost}</Fact>
						<Fact label={text.whoMakes}>{owner ? maker(owner) : '–'}</Fact>
						<Fact label={token.change}>{token.fixed}</Fact>
					</Section>
				{/if}
				<Note>{text.nothingYet}</Note>
			{/snippet}
		</Split>
	{/if}
</TokensPage>

{#if review}
	{const { collection } = $derived(review)}
	<Execute
		title={fill(token.reviewTitle, collection.name.trim())}
		submit={token.now}
		steps={[review.call]}
		abi={ABIS.KisiFactory}
		final={text.reviewFinal}
		people={review.owner && [review.owner]}
		stay
		onclose={() => (review = undefined)}
		{onsent}
	>
		<Group>
			<Fact label={token.symbol}>{collection.symbol.trim()}</Fact>
			<Fact label={text.most}>{formatInteger(String(collection.maxSupply))}</Fact>
			<Fact label={text.whoMakes}>{maker(collection.owner)}</Fact>
			{#if collection.baseUri.trim()}<Fact label={text.start}>{collection.baseUri.trim()}</Fact>{/if}
		</Group>
		{#if collection.owner !== app.address}
			<div class="card"><AddressText address={collection.owner} /></div>
		{/if}
	</Execute>
{/if}

<style>
	.more {
		padding: 0 14px;
		border-radius: 12px;
		background: var(--panel);
		box-shadow: inset 0 0 0 1px var(--rim);
	}

	:global(.desktop) .more {
		border: 1px solid var(--line);
		background: var(--ground);
	}

	a.button {
		text-decoration: none;
	}

	:global(.desktop) .button.fit {
		align-self: flex-start;
	}
</style>
