<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { nameOf, shortAddress } from '#lib/format.ts';
	import { fromStrangers, type AboutYou } from '#lib/kit/lists.ts';
	import * as texts from '#lib/kit/texts/proofs.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import Disclosure from '#lib/ui/Disclosure.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Section from '../Section.svelte';
	import ProofRows from './ProofRows.svelte';

	let { all, more, onmore }: { all: AboutYou[]; more: boolean; onmore: () => void } = $props();

	const text = $derived(pick(texts).list);
	const strangers = $derived(fromStrangers(all));

	const rowsOf = (list: AboutYou[]) =>
		list.map(({ id, content, title, verdict, who }) => ({
			id,
			content,
			title: title ?? text.unknownTopic,
			who: who.isUser ? pick(common).name.mine : (who.contact ?? who.kisiName ?? shortAddress(who.address)),
			state: verdict.state,
			issued: verdict.state === 'unknown' ? undefined : verdict.issued
		}));
	const known = $derived(rowsOf(all.filter((proof) => !strangers.includes(proof))));
</script>

{#if all.length === 0}
	<Section>
		<h2>{text.noneYou}</h2>
		<p class="muted">{text.noneYouText}</p>
		<CopyButton text={app.address} label={nameOf(app.address)} />
	</Section>
{:else}
	{#if known.length}<ProofRows title={text.aboutYou} whoTitle={pick(texts).check.by} rows={known} />{/if}
	{#if strangers.length || more}
		<Section>
			<Disclosure label={fill(text.strangers, strangers.length)}>
				<p class="muted">{text.strangersText}</p>
				<ProofRows title="" whoTitle={pick(texts).check.by} rows={rowsOf(strangers)} plain />
				{#if more}
					<button class="button quiet fit" type="button" onclick={onmore}>{text.more}</button>
				{/if}
			</Disclosure>
		</Section>
	{/if}
	<Note icon="eye">{text.public}</Note>
{/if}

<style>
	h2 {
		font-size: 15px;
		font-weight: 600;
	}
</style>
