<script lang="ts">
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { aboutYou, byYou } from '#lib/kit/lists.ts';
	import * as texts from '#lib/kit/texts/proofs.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import Choice from '#lib/ui/Choice.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Page from '#lib/ui/Page.svelte';
	import { here, isDesktop } from '#lib/view.ts';
	import KitGate from '../KitGate.svelte';
	import Section from '../Section.svelte';
	import AboutYou from './AboutYou.svelte';
	import ByYou from './ByYou.svelte';
	import ProofTabs from './ProofTabs.svelte';

	const STEP = 50;
	const text = $derived(pick(texts).list);
	const by = $derived(page.url.searchParams.get('list') === 'by');

	let most = $state(STEP);
	let about = $state.raw<Awaited<ReturnType<typeof aboutYou>>>();
	let issued = $state.raw<Awaited<ReturnType<typeof byYou>>>();
	let offline = $state(false);

	async function load(byUser: boolean, shown: number) {
		offline = false;
		try {
			if (byUser) issued = await byYou(shown);
			else about = await aboutYou(shown);
		} catch {
			offline = true;
		}
	}

	// Not with every news of the node, only once it runs and for another list
	const ready = $derived(!!app.status && !!app.kit);
	$effect(() => {
		const [byUser, shown] = [by, most];
		if (ready) untrack(() => void load(byUser, shown));
	});
</script>

<Page title={pick(common).menu.proofs} back={isDesktop() ? undefined : here('/more')} wide>
	<ProofTabs />
	<KitGate>
		{#if !isDesktop()}
			<Section>
				<div>
					<h2>{text.check}</h2>
					<p class="muted">{text.checkText}</p>
				</div>
				<div class="two">
					<a class="button" href={here('/proofs/check')}><Icon name="search" />{pick(texts).check.now}</a>
					<a class="button quiet" href={here('/proofs/issue')}><Icon name="plus" />{text.issue}</a>
				</div>
			</Section>
			<Choice
				label={pick(common).menu.proofs}
				options={[
					{ value: 'about', label: text.aboutYou },
					{ value: 'by', label: text.byYou }
				]}
				value={by ? 'by' : 'about'}
				onchange={(value) => goto(value === 'by' ? '?list=by' : here('/proofs'), { replaceState: true })}
			/>
		{/if}
		{#if offline}
			<p class="error" role="alert">{text.offline}</p>
			<button class="button fit" type="button" onclick={() => load(by, most)}>{pick(common).fail.again}</button>
		{:else if by && issued}
			<ByYou {...issued} onmore={() => (most += STEP)} />
		{:else if !by && about}
			<AboutYou all={about.list} more={about.more} onmore={() => (most += STEP)} />
		{:else}
			<p class="muted" role="status">{t().common.loading}</p>
		{/if}
	</KitGate>
</Page>

<style>
	h2 {
		font-size: 15px;
		font-weight: 600;
	}

	.two {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
	}

	.two > * {
		flex: 1 1 140px;
	}
</style>
