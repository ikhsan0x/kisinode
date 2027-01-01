<script lang="ts">
	import type { Hex } from 'viem';
	import { goto } from '$app/navigation';
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { ABIS } from '#lib/kit/contracts.ts';
	import {
		MOST_TEXT,
		MOST_TOPIC,
		claimFor,
		endOfDay,
		looksLikeName,
		namesOf,
		readClass,
		type Problem,
		type Pupil
	} from '#lib/kit/issue.ts';
	import { issuedHere, keepIssued } from '#lib/kit/issued.ts';
	import { readPerson } from '#lib/kit/people.ts';
	import type { Claim } from '#lib/kit/proofLink.ts';
	import { MOST_AT_ONCE, contentOf, issueCalls, stateOf, topicOf } from '#lib/kit/proofs.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import * as texts from '#lib/kit/texts/proofs.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import { shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Receiver } from '#lib/nameService.ts';
	import type { Call } from '#lib/node/types.ts';
	import Choice from '#lib/ui/Choice.svelte';
	import Execute from '#lib/ui/Execute.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
	import { here, isDesktop } from '#lib/view.ts';
	import KitGate from '../KitGate.svelte';
	import PersonField from '../PersonField.svelte';
	import Section from '../Section.svelte';
	import Split from '../Split.svelte';
	import Waiting from '../Waiting.svelte';
	import FileDrop, { type Fingerprinted } from './FileDrop.svelte';
	import IssueDone from './IssueDone.svelte';
	import ProofTabs from './ProofTabs.svelte';

	interface Planned {
		/** What the form said. The same secrets are used again if nothing has changed. */
		key: string;
		claims: Claim[];
		/** Of the people in a class. */
		names: string[];
		expires: number;
		steps: Call[];
	}

	const text = $derived(pick(texts).issue);
	const check = $derived(pick(texts).check);
	let topic = $state('');
	let kind = $state<'doc' | 'text' | 'class'>('text');
	let said = $state('');
	let doc = $state.raw<Fingerprinted>();
	let receiver = $state.raw<Receiver>();
	let list = $state('');
	let ends = $state<'forever' | 'day'>('forever');
	let date = $state('');
	let planned = $state.raw<Planned>();
	let reviewing = $state(false);
	let failure = $state('');
	let sent = $state('');
	let done = $state(false);

	const today = new Date(Date.now() - new Date().getTimezoneOffset() * 60_000).toISOString().slice(0, 10);
	const clean = (value: string) => value.trim().normalize('NFC');

	let pupils = $state.raw<Pupil[]>([]);
	let problems = $state.raw<Problem[]>([]);
	let total = $state(0);
	let reading = $state(false);
	$effect(() => {
		const typed = kind === 'class' ? list : '';
		let outdated = false;
		reading = true;
		void readClass(typed).then((found) => {
			if (outdated) return;
			({ pupils, problems, total } = found);
			reading = false;
		});
		return () => (outdated = true);
	});

	const names = $derived(
		kind === 'class'
			? pupils.flatMap(({ receiver, name }) => namesOf(receiver, name))
			: receiver
				? namesOf(receiver)
				: []
	);
	const named = $derived(looksLikeName(topic, names));
	const complete = $derived(
		!!clean(topic) &&
			(kind === 'class'
				? !reading && pupils.length > 0 && problems.length === 0 && total <= MOST_AT_ONCE
				: kind === 'doc'
					? !!doc
					: !!clean(said)) &&
			(ends === 'forever' || date >= today)
	);

	const problemText = ({ kind, name }: Problem) =>
		({ nobody: fill(text.nobody, name), noText: text.errLine, long: text.errLong })[kind];

	async function claimsNow(issuer: Hex): Promise<{ claims: Claim[]; names: string[] }> {
		const about = clean(topic);
		if (kind === 'class') {
			const claims = pupils.map((pupil) => claimFor(issuer, about, { text: pupil.text }, pupil.receiver));
			return { claims, names: pupils.map(({ name }) => name) };
		}
		const content = kind === 'doc' ? { print: doc!.print, file: doc!.name } : { text: clean(said) };
		return { claims: [claimFor(issuer, about, content, receiver)], names: [] };
	}

	/** Whether this wallet has confirmed exactly this before, and it still counts. */
	async function exists(issuer: Hex, claim: Claim): Promise<boolean> {
		const before = issuedHere(issuer).find(
			(proof) =>
				proof.claim.topic === claim.topic &&
				proof.claim.subject === claim.subject &&
				proof.claim.text === claim.text &&
				proof.claim.print === claim.print
		);
		if (!before) return false;
		const key = { issuer, topic: topicOf(claim.topic), subject: claim.subject, content: before.content };
		return (await stateOf(key)).state === 'counts';
	}

	async function review(event: SubmitEvent) {
		event.preventDefault();
		if (!complete || named) return;
		failure = '';
		try {
			const issuer = (await readPerson(app.address)).hex.toLowerCase() as Hex;
			const expires = ends === 'day' ? endOfDay(date) : 0;
			const key = JSON.stringify([issuer, topic, kind, said, doc, receiver?.hex, list, expires]);
			if (planned?.key !== key) {
				const { claims, names } = await claimsNow(issuer);
				const isNewTopic = !issuedHere(issuer).some(({ claim }) => claim.topic === claims[0].topic);
				const proofs = claims.map((claim) => ({ subject: claim.subject, content: contentOf(claim) }));
				const steps = issueCalls(proofs, claims[0].topic, expires, isNewTopic);
				planned = { key, claims, names, expires, steps };
			}
			if (kind !== 'class' && (await exists(issuer, planned.claims[0]))) failure = text.exists;
			else reviewing = true;
		} catch {
			failure = t().errors.unexpected;
		}
	}
</script>

{#snippet side()}
	{#if isDesktop()}
		<Section title={text.secretTitle}>
			<Note icon="lock">{text.secretText}</Note>
			<Note icon="key">{text.keep}</Note>
		</Section>
	{/if}
{/snippet}

{#snippet form()}
	<form class="stack" onsubmit={review}>
		<div>
			<label class="label" for="proof-topic">{text.topic}</label>
			<input
				id="proof-topic"
				class="field"
				autocomplete="off"
				maxlength={MOST_TOPIC}
				aria-invalid={named}
				aria-describedby="proof-topic-hint"
				bind:value={topic}
			/>
			{#if named}<p class="small error" role="alert">{text.namesInTopic}</p>{/if}
			<p id="proof-topic-hint" class="small muted hint">{text.topicHint}</p>
		</div>
		<div>
			<span class="label">{text.kind}</span>
			<Choice
				label={text.kind}
				options={[
					{ value: 'doc', label: text.doc },
					{ value: 'text', label: text.text },
					{ value: 'class', label: text.class }
				]}
				value={kind}
				onchange={(value) => (kind = value)}
			/>
		</div>
		{#if kind === 'class'}
			<p class="muted">{text.listText}</p>
			<div>
				<label class="label" for="proof-list">{text.list}</label>
				<textarea id="proof-list" class="field mono" rows="6" spellcheck="false" bind:value={list}></textarea>
			</div>
			{#if total > MOST_AT_ONCE}
				<p class="error" role="alert">{fill(text.tooMany, MOST_AT_ONCE)}</p>
			{:else if problems.length && !reading}
				<div class="error small" role="alert">
					<p><b>{fill(text.errCount, problems.length)}</b></p>
					{#each problems as problem (problem.line)}
						<p><b>{fill(text.line, problem.line)}:</b> <bdi>{problemText(problem)}</bdi></p>
					{/each}
				</div>
			{/if}
		{:else}
			<div hidden={kind !== 'doc'}><FileDrop bind:chosen={doc} /></div>
			{#if kind === 'text'}
				<div>
					<label class="label" for="proof-text">{check.text}</label>
					<textarea
						id="proof-text"
						class="field"
						rows="3"
						dir="auto"
						maxlength={MOST_TEXT}
						placeholder={text.textPh}
						bind:value={said}
					></textarea>
				</div>
			{/if}
			<div>
				<PersonField label={text.for} bind:receiver />
				<p class="small muted hint">{text.forHint}</p>
			</div>
		{/if}
		<div>
			<span class="label">{text.ends}</span>
			<Choice
				label={text.ends}
				options={[
					{ value: 'forever', label: text.forever },
					{ value: 'day', label: text.day }
				]}
				value={ends}
				onchange={(value) => (ends = value)}
			/>
		</div>
		{#if ends === 'day'}
			<div>
				<label class="label" for="proof-date">{text.date}</label>
				<input id="proof-date" class="field" type="date" min={today} bind:value={date} />
				{#if date && date < today}<p class="small error" role="alert">{text.errDate}</p>{/if}
			</div>
		{/if}
		{#if !isDesktop()}
			<Note icon="lock"><b>{text.secretTitle}.</b> {text.secretText} {text.keep}</Note>
		{/if}
		{#if failure}<p class="error" role="alert">{failure}</p>{/if}
		<button class="button fit" disabled={!complete || named}>{t().send.review}</button>
	</form>
{/snippet}

<Page title={isDesktop() ? pick(common).menu.proofs : pick(texts).list.issue} back={isDesktop() ? undefined : `${here('/proofs')}?list=by`} wide>
	<ProofTabs />
	<KitGate>
		{#if done && planned}
			<IssueDone claims={planned.claims} names={planned.names} to={receiver?.address} onsaved={() => goto(`${here('/proofs')}?list=by`)} />
		{:else if sent && planned}
			<Waiting
				id={sent}
				title={planned.claims[0].topic}
				note={text.sending1}
				ondone={() => (done = true)}
				onagain={() => {
					sent = '';
					reviewing = false;
				}}
			/>
		{:else}
			<Split {side}>
				{#if isDesktop()}
					<Section title={pick(texts).list.issue}>{@render form()}</Section>
				{:else}
					{@render form()}
				{/if}
			</Split>
		{/if}
	</KitGate>
</Page>

{#if reviewing && planned && !sent}
	{const { claims, expires, steps } = $derived(planned)}
	<Execute
		title={claims.length === 1 ? text.review1 : fill(text.reviewN, claims.length)}
		submit={text.now}
		{steps}
		abi={ABIS.KisiProofs}
		stay
		final={text.final}
		check={async () => (keepIssued(claims, expires) ? null : text.noRoom)}
		onclose={() => (reviewing = false)}
		onsent={async (id) => {
			sent = id;
		}}
	>
		<Group>
			<Fact label={check.topic}><bdi>{claims[0].topic}</bdi></Fact>
			{#if claims.length === 1}
				{#if claims[0].print}
					<Fact label={check.document}><bdi>{claims[0].file}</bdi></Fact>
				{:else}
					<Fact label={check.text}><bdi>{claims[0].text}</bdi></Fact>
				{/if}
				{#if receiver && kind !== 'class'}
					<Fact label={text.for}>{shortAddress(receiver.address)}</Fact>
				{/if}
			{:else}
				<Fact label={text.for}>{claims.length}</Fact>
			{/if}
			<Fact label={check.ends}>{expires ? date : check.never}</Fact>
			<Fact label={text.as}><span class="mono">{shortAddress(app.address)}</span></Fact>
		</Group>
		<Group>
			<Row icon="eye" label={text.visible} note={text.visibleText} />
			<Row icon="lock" label={text.hidden} note={text.hiddenText} />
		</Group>
	</Execute>
{/if}

<style>
	.hint {
		margin-top: 6px;
	}

	textarea {
		display: block;
		padding-block: 11px;
		resize: vertical;
	}

	:global(.desktop) form > .button {
		align-self: flex-start;
	}
</style>
