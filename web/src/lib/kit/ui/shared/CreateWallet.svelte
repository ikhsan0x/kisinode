<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { ABIS } from '#lib/kit/contracts.ts';
	import { rememberWallet } from '#lib/kit/own.svelte.ts';
	import { planWallet, walletAt, type PlannedWallet } from '#lib/kit/shared.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import * as texts from '#lib/kit/texts/shared.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { explain } from '#lib/i18n/index.svelte.ts';
	import { changedSince } from '#lib/nameService.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import Execute from '#lib/ui/Execute.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import ShareButtons from '#lib/ui/ShareButtons.svelte';
	import { here, isDesktop } from '#lib/view.ts';
	import KitGate from '../KitGate.svelte';
	import Result from '../Result.svelte';
	import Section from '../Section.svelte';
	import Split from '../Split.svelte';
	import Waiting from '../Waiting.svelte';
	import HowItWorks from './HowItWorks.svelte';
	import Payee from './Payee.svelte';
	import PeopleRule, { type Member } from './PeopleRule.svelte';

	const MAX_NAME = 40;
	const text = $derived(pick(texts).list);

	let name = $state('');
	let people = $state.raw<Member[]>([{ address: app.address }]);
	let threshold = $state(1);
	let ok = $state(false);
	let planned = $state.raw<PlannedWallet>();
	let problem = $state('');
	let sent = $state('');
	let done = $state(false);

	async function review(event: SubmitEvent) {
		event.preventDefault();
		problem = '';
		try {
			planned = await planWallet(people.map(({ address }) => address), threshold);
		} catch (error) {
			problem = explain((error as Error).message);
		}
	}

	async function finish() {
		// The own node has to confirm it before anybody pays something in
		done = !!(await walletAt(planned!.address));
		if (!done) problem = t().errors.unexpected;
	}

	function again() {
		sent = '';
		planned = undefined;
	}
</script>

{#snippet side()}{#if isDesktop()}<HowItWorks />{/if}{/snippet}

<Page title={text.create} back={here('/shared')} wide>
	<KitGate>
		{#if done && planned}
			{#snippet actions()}
				<div class="two">
					<a class="button fit" href="{here('/shared/wallet')}?w={planned!.address}&payin=1">{text.putIn}</a>
					<a class="button quiet fit" href="{here('/shared/wallet')}?w={planned!.address}">{text.open}</a>
				</div>
			{/snippet}
			<Result kind="good" title={fill(text.done, name.trim())} {actions}><p>{text.doneText}</p></Result>
			<Section title={text.address}>
				<AddressText address={planned.address} />
				<ShareButtons text={planned.address} />
			</Section>
			<Note>{text.lost}</Note>
		{:else if sent}
			<Waiting id={sent} title={fill(text.creating, name.trim())} note={text.create} ondone={finish} onagain={again} />
			{#if problem}<p class="error" role="alert">{problem}</p>{/if}
		{:else}
			<Split {side}>
				<form class="stack" onsubmit={review}>
					<div>
						<label class="label" for="wallet-name">{pick(common).name.private}</label>
						<input
							id="wallet-name"
							class="field"
							autocomplete="off"
							maxlength={MAX_NAME}
							placeholder="Kas XI RPL 1"
							required
							bind:value={name}
						/>
					</div>
					<PeopleRule bind:people bind:threshold bind:ok fixed={app.address} />
					{#if problem}<p class="error" role="alert">{problem}</p>{/if}
					<button class="button fit" disabled={!ok || !name.trim()}>{t().send.review}</button>
				</form>
			</Split>
		{/if}
	</KitGate>
</Page>

{#if planned && !sent}
	<Execute
		title={fill(text.reviewTitle, name.trim())}
		submit={text.now}
		steps={[planned.call]}
		abi={ABIS.SharedWalletFactory}
		stay
		final={text.lost}
		check={() => changedSince(people)}
		onclose={() => (planned = undefined)}
		onsent={async (id) => {
			rememberWallet(planned!.address, name);
			sent = id;
		}}
	>
		<Group>
			{#each people as { address, name } (address)}<Payee {address} {name} />{/each}
			<Fact label={text.howMany}>{fill(text.ruleShort, threshold, people.length)}</Fact>
		</Group>
		<Note>{text.reviewCheck}</Note>
	</Execute>
{/if}

<style>
	.two {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
	}

	.two > * {
		flex: 1;
	}

	:global(.desktop) .two > * {
		flex: none;
	}

	:global(.desktop) form > .button {
		align-self: flex-start;
	}
</style>
