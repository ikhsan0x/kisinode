<script lang="ts">
	/** The links of a whole class, which have to be saved and handed out. */
	import { pick } from '#lib/desktop/texts/index.ts';
	import { saveCsv } from '#lib/csv.ts';
	import { shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { linkRows } from '#lib/kit/issue.ts';
	import { linkOf, type Claim } from '#lib/kit/proofLink.ts';
	import * as texts from '#lib/kit/texts/proofs.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Section from '../Section.svelte';
	import Warning from '../Warning.svelte';
	import PrintSheet from './PrintSheet.svelte';
	import { publicPage } from './publicPage.ts';

	let { claims, names }: { claims: Claim[]; names: string[] } = $props();

	const SHOWN = 3;
	const text = $derived(pick(texts).issue);
	const canShare = 'share' in navigator;
	let all = $state(false);

	/** An address that was typed as it is. */
	const short = (name: string) => (/^kisi\w{33}$/.test(name) ? shortAddress(name) : name);

	function save() {
		const titles = [text.csvName, pick(texts).check.topic, text.csvText, text.csvLink];
		saveCsv('proofs', linkRows(titles, claims, names, publicPage()));
	}

	/** Rejects if the user changes their mind. */
	const share = (claim: Claim) => void navigator.share({ text: linkOf(claim, publicPage()) }).catch(() => {});
</script>

<Warning title={text.saveFirst}><p>{text.saveFirstText}</p></Warning>
<div class="actions">
	<button class="button fit" type="button" onclick={save}><Icon name="down" />{text.saveAll}</button>
	<button class="button quiet fit" type="button" onclick={() => print()}>
		<Icon name="file" />{text.print}
	</button>
</div>
<Section title={pick(texts).one.link} rows>
	{#each all ? claims : claims.slice(0, SHOWN) as claim, i (claim.secret)}
		<div class="pupil">
			<span class="who">
				<bdi>{short(names[i])}</bdi>
				<bdi class="small muted">{claim.text}</bdi>
			</span>
			<CopyButton text={linkOf(claim, publicPage())} label={short(names[i])} bare />
			{#if canShare}
				<button class="icon-button" type="button" aria-label="{t().common.share}: {short(names[i])}" onclick={() => share(claim)}>
					<Icon name="share" size={18} />
				</button>
			{/if}
		</div>
	{/each}
	{#if !all && claims.length > SHOWN}
		<button class="more" type="button" onclick={() => (all = true)}>{fill(text.more, claims.length - SHOWN)}</button>
	{/if}
</Section>
<PrintSheet {claims} {names} />

<style>
	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
	}

	.pupil {
		display: flex;
		align-items: center;
		gap: 8px;
		min-height: 52px;
	}

	.who {
		display: flex;
		flex: 1;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
		font-weight: 500;
	}

	.who .small {
		font-weight: 400;
	}

	.more {
		width: 100%;
		min-height: 48px;
		color: var(--accent);
		text-align: left;
	}
</style>
