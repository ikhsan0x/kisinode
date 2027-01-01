<script lang="ts">
	/** What has to be done with the links, now that the proofs count. */
	import { pick } from '#lib/desktop/texts/index.ts';
	import { nameOf } from '#lib/format.ts';
	import type { Claim } from '#lib/kit/proofLink.ts';
	import * as texts from '#lib/kit/texts/proofs.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import Result from '../Result.svelte';
	import Section from '../Section.svelte';
	import Warning from '../Warning.svelte';
	import ClassDone from './ClassDone.svelte';
	import ProofLink from './ProofLink.svelte';

	interface Props {
		claims: Claim[];
		/** Of the people in a class. */
		names: string[];
		/** Whom a single one is for. */
		to?: string;
		onsaved: () => void;
	}

	let { claims, names, to, onsaved }: Props = $props();

	const text = $derived(pick(texts).issue);
</script>

<Result kind="good" title={names.length ? fill(text.doneN, claims.length) : text.done1}>
	<p><bdi>{claims[0].topic}</bdi></p>
</Result>
{#if names.length}
	<ClassDone {claims} {names} />
{:else}
	<Warning title={to ? fill(text.hand, nameOf(to)) : text.handNobody}><p>{text.handText}</p></Warning>
	<Section title={pick(texts).one.link}><ProofLink claim={claims[0]} /></Section>
{/if}
<button class="button quiet fit" type="button" onclick={onsaved}>{names.length ? text.saved : text.saved1}</button>
