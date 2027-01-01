<script lang="ts">
	/** The answer about one proof. A green check is only for issuers that the user knows. */
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { shortAddress } from '#lib/format.ts';
	import { cleanText } from '#lib/kit/contracts.ts';
	import { isKnown, type Who } from '#lib/kit/people.ts';
	import type { Claim } from '#lib/kit/proofLink.ts';
	import type { Verdict } from '#lib/kit/proofs.ts';
	import * as texts from '#lib/kit/texts/proofs.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Result from '../Result.svelte';
	import Section from '../Section.svelte';
	import Warning from '../Warning.svelte';
	import FileDrop, { type Fingerprinted } from './FileDrop.svelte';
	import Quoted from './Quoted.svelte';
	import { dayOf, momentOf } from './dates.ts';

	interface Props {
		claim: Claim;
		verdict: Verdict;
		/** The issuer. */
		who: Who;
		/** The subject, as far as it can be told. */
		about?: Who;
		onedit: () => void;
		onanother: () => void;
	}

	let { claim, verdict, who, about, onedit, onanother }: Props = $props();

	const text = $derived(pick(texts).check);
	const known = $derived(isKnown(who));
	const short = $derived(shortAddress(who.address));
	const issuer = $derived(who.contact ?? who.kisiName ?? short);
	const subject = $derived(
		about && (about.isUser ? text.you : (about.contact ?? about.kisiName ?? shortAddress(about.address)))
	);

	/** The document that the user has at hand. */
	let own = $state.raw<Fingerprinted>();
	const same = $derived(own?.print === claim.print);
	$effect(() => {
		void claim;
		own = undefined;
	});
</script>

{#snippet stranger()}
	{#if !known}
		<Warning title={text.strangerTitle}><p>{text.stranger}</p></Warning>
	{/if}
{/snippet}

{#if verdict.state === 'counts'}
	<Result kind={known ? 'good' : 'unsure'} title={text.yes}>
		<p>{fill(text.yesText, issuer)}</p>
		{#snippet actions()}{@render stranger()}{/snippet}
	</Result>
	{#if claim.print}
		{#if own}
			<Result
				kind={!same ? 'bad' : known ? 'good' : 'unsure'}
				icon={same ? 'file' : 'close'}
				title={fill(same ? text.same : text.differs, own.name)}
			>
				<p>{same ? text.local : text.differsText}</p>
			</Result>
		{/if}
		<!-- One and the same, or choosing another file would stop its own reading -->
		<div class={['stack', { card: !own }]}>
			{#if !own}<p>{text.compare}</p>{/if}
			<FileDrop bind:chosen={own} small={!own} />
			{#if !own}<p class="small muted">{text.local}</p>{/if}
		</div>
	{/if}
	{#if known}<Note icon="help">{fill(text.trust, who.kisiName ?? short)}</Note>{/if}
{:else if verdict.state === 'ended'}
	<Result kind="unsure" icon="clock" title={text.late}>
		<p>{fill(text.lateText, dayOf(verdict.expires))}</p>
		{#snippet actions()}{@render stranger()}{/snippet}
	</Result>
{:else if verdict.state === 'revoked'}
	<Result kind="bad" title={text.taken}>
		<p>{fill(text.takenText, issuer, dayOf(verdict.revoked))}</p>
		{#snippet actions()}{@render stranger()}{/snippet}
	</Result>
{:else}
	<Result kind="bad" icon="help" title={text.no}>
		<p>{text.noText}</p>
		{#snippet actions()}
			<ul class="stack causes">
				<li>{text.no1}</li>
				<li>{text.no2}</li>
				<li>{text.no3}</li>
			</ul>
			<p>{text.no4}</p>
		{/snippet}
	</Result>
	<button class="button fit" type="button" onclick={onedit}>{text.edit}</button>
{/if}

{#if verdict.state !== 'unknown'}
	<Section title={text.details} rows>
		<Fact label={text.topic}><bdi>{claim.topic}</bdi></Fact>
		{#if claim.print}
			<Fact label={text.document}>
				<span class="mono">{claim.print.slice(2, 10)}…{claim.print.slice(-4)}</span>
				{#if claim.file}
					<span class="small muted file">{text.fileInLink} <bdi>{cleanText(claim.file, 80)}</bdi></span>
				{/if}
			</Fact>
		{:else}
			<div class="said">
				<span class="muted">{text.text}</span>
				<Quoted text={claim.text ?? ''} />
			</div>
		{/if}
		{#if subject}<Fact label={text.subject}><bdi>{subject}</bdi></Fact>{/if}
		{#if verdict.issued}<Fact label={text.confirmed}>{momentOf(verdict.issued)}</Fact>{/if}
		{#if verdict.state === 'revoked'}
			<Fact label={pick(texts).list.taken}>{momentOf(verdict.revoked)}</Fact>
		{:else}
			<Fact label={text.ends}>{verdict.expires ? momentOf(verdict.expires) : text.never}</Fact>
		{/if}
	</Section>
	<Section title={text.by}>
		<p class="issuer">
			<b><bdi>{who.isUser ? text.you : issuer}</bdi></b>
			{#if who.contact && who.kisiName}<span class="muted">{who.kisiName}</span>{/if}
		</p>
		<AddressText address={who.address} />
	</Section>
{/if}

<button class="button quiet fit" type="button" onclick={onanother}>{text.another}</button>

<style>
	.causes li::before {
		content: '› ';
		color: var(--muted);
	}

	.causes {
		gap: 8px;
		font-size: 14px;
	}

	.said {
		display: flex;
		flex-direction: column;
		gap: 6px;
		padding: 10px 0;
	}

	.file {
		display: block;
	}

	.issuer {
		overflow-wrap: anywhere;
	}
</style>
