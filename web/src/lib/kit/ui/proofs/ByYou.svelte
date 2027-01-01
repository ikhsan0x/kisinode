<script lang="ts">
	import { pick } from '#lib/desktop/texts/index.ts';
	import { saveCsv } from '#lib/csv.ts';
	import { nameOf } from '#lib/format.ts';
	import { linkRows } from '#lib/kit/issue.ts';
	import type { Listed } from '#lib/kit/lists.ts';
	import * as texts from '#lib/kit/texts/proofs.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import Note from '#lib/ui/Note.svelte';
	import { here } from '#lib/view.ts';
	import Section from '../Section.svelte';
	import ProofRows from './ProofRows.svelte';
	import { publicPage } from './publicPage.ts';

	interface Props {
		list: Listed[];
		total: number;
		hints: boolean;
		onmore: () => void;
	}

	let { list, total, hints, onmore }: Props = $props();

	const text = $derived(pick(texts).list);
	const rows = $derived(
		list.map(({ id, content, title, to, verdict }) => ({
			id,
			content,
			title: title ?? text.unknownTopic,
			who: to ? nameOf(to) : '',
			state: verdict.state,
			issued: verdict.state === 'unknown' ? undefined : verdict.issued
		}))
	);
	const kept = $derived(list.flatMap(({ kept, to }) => (kept ? [{ claim: kept.claim, name: to ? nameOf(to) : '' }] : [])));

	function save() {
		const issue = pick(texts).issue;
		const titles = [issue.csvName, pick(texts).check.topic, issue.csvText, issue.csvLink];
		const claims = kept.map(({ claim }) => claim);
		saveCsv('proofs', linkRows(titles, claims, kept.map(({ name }) => name), publicPage()));
	}
</script>

{#if total === 0}
	<Section>
		<h2>{text.noneBy}</h2>
		<p class="muted">{text.noneByText}</p>
		<a class="button fit" href={here('/proofs/issue')}><Icon name="plus" size={18} />{text.issue}</a>
	</Section>
{:else}
	<ProofRows title={text.byYou} whoTitle={pick(texts).issue.for} {rows} />
	{#if list.length < total}<button class="button quiet fit" type="button" onclick={onmore}>{text.more}</button>{/if}
	{#if kept.length}
		<button class="button quiet fit" type="button" onclick={save}>
			<Icon name="down" />{pick(texts).issue.saveAll}
		</button>
	{/if}
{/if}
{#if !hints}<Note>{text.noHints}</Note>{/if}

<style>
	h2 {
		font-size: 15px;
		font-weight: 600;
	}
</style>
