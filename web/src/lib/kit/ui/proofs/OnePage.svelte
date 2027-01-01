<script lang="ts">
	/** One proof that the user has issued, or that is about the user. */
	import { untrack } from 'svelte';
	import type { Hex } from 'viem';
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { ABIS } from '#lib/kit/contracts.ts';
	import { forgetIssued } from '#lib/kit/issued.ts';
	import { oneProof, type Listed } from '#lib/kit/lists.ts';
	import { readPerson, whoIs, type Who } from '#lib/kit/people.ts';
	import { revokeCall, stateOf } from '#lib/kit/proofs.ts';
	import * as texts from '#lib/kit/texts/proofs.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import { shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import Execute from '#lib/ui/Execute.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import { here } from '#lib/view.ts';
	import KitGate from '../KitGate.svelte';
	import Section from '../Section.svelte';
	import Waiting from '../Waiting.svelte';
	import Warning from '../Warning.svelte';
	import ProofLink from './ProofLink.svelte';
	import StateTag from './StateTag.svelte';
	import { momentOf } from './dates.ts';

	interface Loaded {
		proof: Listed;
		issuer: Who;
		subject?: Who;
		byUser: boolean;
	}

	/** In seconds. A transaction that has not arrived by then never will. */
	const ARRIVED_BY_THEN = 300;
	const text = $derived(pick(texts).one);
	const check = $derived(pick(texts).check);
	const content = $derived(page.url.searchParams.get('p') as Hex);
	/** `null` if there is no such proof, and missing while it is looked up. */
	let loaded = $state.raw<Loaded | null>();
	let offline = $state(false);
	let taking = $state(false);
	let agreed = $state(false);
	let sent = $state('');

	async function load() {
		offline = false;
		try {
			const proof = await oneProof(content);
			if (!proof) return void (loaded = null);
			const me = (await readPerson(app.address)).hex.toLowerCase();
			const issuer = await whoIs(proof.issuer);
			const subject = proof.subject ? await whoIs(proof.subject) : undefined;
			loaded = { proof, issuer, subject, byUser: proof.issuer === me };
		} catch {
			offline = true;
		}
	}

	// Only once the node runs, and again for another proof. Not with every news of the node
	const ready = $derived(!!app.status && !!app.kit);
	$effect(() => {
		void content;
		if (ready) untrack(() => void load());
	});

	const title = $derived(loaded?.proof.title ?? pick(texts).list.unknownTopic);
	const personOf = ({ isUser, contact, kisiName, address }: Who) =>
		isUser ? check.you : (contact ?? kisiName ?? shortAddress(address));

	async function taken() {
		// The chain says when, not this page
		loaded = { ...loaded!, proof: { ...loaded!.proof, verdict: await stateOf(loaded!.proof) } };
		sent = '';
	}
</script>

<Page title={text.title} back={`${here('/proofs')}${loaded?.byUser ? '?list=by' : ''}`}>
	<KitGate>
		{#if offline}
			<p class="error" role="alert">{pick(texts).list.offline}</p>
			<button class="button fit" type="button" onclick={load}>{pick(common).fail.again}</button>
		{:else if loaded === null}
			<p role="status">{text.missing}</p>
		{:else if !loaded}
			<p class="muted" role="status">{t().common.loading}</p>
		{:else if sent}
			<Waiting id={sent} {title} note={text.taking} ondone={taken} onagain={() => (sent = '')} />
		{:else}
			{const { proof, issuer, subject, byUser } = $derived(loaded)}
			{const { verdict, kept } = $derived(proof)}
			<section class="head">
				<h2 class="title"><bdi>{title}</bdi></h2>
				<StateTag state={verdict.state} />
			</section>
			{#if verdict.state === 'unknown'}
				<Note icon="clock">{pick(texts).list.notSeenText}</Note>
			{/if}
			{#if !byUser}
				<Note icon="key">{text.aboutNote}</Note>
			{:else if verdict.state !== 'revoked'}
				{#if kept}
					<Section title={text.link}><ProofLink claim={kept.claim} /></Section>
				{:else}
					<Note icon="key">{text.noLink}</Note>
				{/if}
			{/if}
			<Section title={check.details} rows>
				{#if byUser && subject}<Fact label={pick(texts).issue.for}><bdi>{personOf(subject)}</bdi></Fact>{/if}
				{#if !byUser}<Fact label={check.by}><bdi>{personOf(issuer)}</bdi></Fact>{/if}
				{#if verdict.state !== 'unknown' && verdict.issued}
					<Fact label={check.confirmed}>{momentOf(verdict.issued)}</Fact>
				{/if}
				{#if verdict.state === 'revoked'}
					<Fact label={pick(texts).list.taken}>{momentOf(verdict.revoked)}</Fact>
				{:else if verdict.state !== 'unknown'}
					<Fact label={check.ends}>{verdict.expires ? momentOf(verdict.expires) : check.never}</Fact>
				{/if}
			</Section>
			{#if !byUser}
				<Section title={check.by}><AddressText address={issuer.address} /></Section>
			{:else if verdict.state === 'revoked'}
				<Note>{text.takeText}</Note>
			{:else if verdict.state === 'unknown'}
				<!-- Not right away, because its transaction may still be on its way, and the
				     secret would be lost -->
				{#if kept && app.now - kept.issued > ARRIVED_BY_THEN}
					<a class="button quiet fit" href="{here('/proofs')}?list=by" onclick={() => forgetIssued(proof.content)}>
						{pick(texts).list.remove}
					</a>
				{/if}
			{:else}
				<button class="button danger fit" type="button" onclick={() => ((taking = true), (agreed = false))}>
					{text.takeBack}
				</button>
			{/if}
		{/if}
	</KitGate>
</Page>

{#if taking && loaded && !sent}
	<Execute
		title={text.takeTitle}
		submit={text.takeNow}
		steps={[revokeCall(loaded.proof)]}
		abi={ABIS.KisiProofs}
		stay
		check={async () => (agreed ? null : text.takeFirst)}
		onclose={() => (taking = false)}
		onsent={async (id) => {
			sent = id;
			taking = false;
		}}
	>
		<Warning title={pick(texts).one.final} agree={text.takeCheck} bind:agreed>
			<p>{text.takeText}</p>
		</Warning>
	</Execute>
{/if}

<style>
	.head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
	}

	h2 {
		min-width: 0;
		overflow-wrap: anywhere;
		font-size: 24px;
	}
</style>
