<script lang="ts">
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { formatAmount, nameOf, paymentLink, shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { oneWallet } from '#lib/kit/own.svelte.ts';
	import { holdingsOf } from '#lib/kit/shared.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import * as texts from '#lib/kit/texts/shared.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import PaymentCode from '#lib/ui/PaymentCode.svelte';
	import Row from '#lib/ui/Row.svelte';
	import ShareButtons from '#lib/ui/ShareButtons.svelte';
	import { here } from '#lib/view.ts';
	import KitGate from '../KitGate.svelte';
	import Person from '../Person.svelte';
	import Result from '../Result.svelte';
	import Section from '../Section.svelte';
	import Split from '../Split.svelte';
	import AddWallet from './AddWallet.svelte';
	import ProposalRow from './ProposalRow.svelte';

	/** Ended ones at first. */
	const FEW = 5;
	const text = $derived(pick(texts).list);
	const address = $derived(page.url.searchParams.get('w') ?? '');
	const found = oneWallet(() => address);
	const wallet = $derived(found.value);
	const holdings = latest(() => holdingsOf(address), { timed: false });
	const isOwner = $derived(!!wallet?.owners.includes(app.address));
	const isOpen = ({ state }: { state: string }) => state === 'open' || state === 'ready';
	const open = $derived(wallet?.proposals.filter(isOpen) ?? []);
	const past = $derived(wallet?.proposals.filter((proposal) => !isOpen(proposal)) ?? []);

	let all = $state(false);
	let paying = $state(page.url.searchParams.has('payin'));
	let naming = $state(false);
</script>

{#snippet rule()}
	{#if wallet}<span class="small muted">{fill(text.rule, wallet.threshold, wallet.owners.length)}</span>{/if}
{/snippet}
{#snippet more()}
	{#if past.length > FEW && !all}
		<button class="link" type="button" onclick={() => (all = true)}>{t().common.all}</button>
	{/if}
{/snippet}
{#snippet side()}
	{#if wallet}
		<Section title={text.people} aside={rule} rows>
			{#each wallet.owners as owner (owner)}<Person address={owner} />{/each}
			{#if isOwner}
				<Row
					icon="people"
					label={text.changePeople}
					note={fill(text.changeNote, wallet.threshold, wallet.owners.length)}
					href="{here('/shared/people')}?w={address}"
				/>
			{/if}
		</Section>
		<Note>{text.lost}</Note>
	{/if}
{/snippet}

<Page title={nameOf(address)} back={here('/shared')} wide>
	<KitGate>
		{#if wallet === null}
			<Result kind="bad" title={nameOf(address)}><p>{text.notReal}</p></Result>
		{:else if wallet}
			<Split {side}>
				<Section>
					<div>
						<p class="muted">{pick(common).balance}</p>
						<p class="balance numeric" data-testid="shared-balance">
							{formatAmount(wallet.balance)} <small>KISI</small>
						</p>
						{#each holdings.value?.list ?? [] as { token, amount } (token.address)}
							<p class="muted numeric">{formatAmount(amount)} {token.symbol}</p>
						{/each}
						{#if holdings.value?.more}<p class="small muted">{text.moreTokens}</p>{/if}
						<CopyButton text={address} label={shortAddress(address)} />
					</div>
					<div class="two">
						{#if isOwner}
							<a class="button fit" href="{here('/shared/propose')}?w={address}">
								<Icon name="up" size={18} />{text.propose}
							</a>
						{/if}
						<button class="button quiet fit" type="button" onclick={() => (paying = true)}>
							<Icon name="down" size={18} />{text.putIn}
						</button>
					</div>
				</Section>
				{#if !isOwner}<Note>{pick(texts).proposal.notYours}</Note>{/if}
				{#if !settings.nameOf(address)}
					<Section rows>
						<Row icon="plus" label={pick(common).name.private} onclick={() => (naming = true)} />
					</Section>
				{/if}
				<Section title={text.waiting} rows={open.length > 0}>
					{#each open as proposal (proposal.id)}
						<ProposalRow {wallet} {proposal} />
					{:else}
						<p class="muted">{text.nothingWaits}</p>
					{/each}
				</Section>
				{#if past.length > 0}
					<Section title={text.before} aside={more} rows>
						{#each all ? past : past.slice(0, FEW) as proposal (proposal.id)}
							<ProposalRow {wallet} {proposal} />
						{/each}
					</Section>
				{/if}
			</Split>
		{/if}
	</KitGate>
</Page>

{#if paying && wallet}
	<Dialog label={text.putIn} onclose={() => (paying = false)}>
		<h2 class="title">{text.putIn}</h2>
		<PaymentCode link={paymentLink(address, null)} amount={null} />
		<div class="card"><AddressText {address} /></div>
		<p class="small muted">{text.receiveNote}</p>
		<a class="button" href="{here('/send')}?to={address}">{t().home.send}</a>
		<ShareButtons text={address} />
	</Dialog>
{/if}
{#if naming}<AddWallet {address} onclose={() => (naming = false)} />{/if}

<style>
	h2 {
		font-size: 20px;
	}

	.balance {
		overflow-wrap: anywhere;
		font-size: 38px;
		font-weight: 700;
		line-height: 1.2;
	}

	.balance small {
		color: var(--muted);
		font-size: 17px;
		font-weight: 600;
	}

	.two {
		display: flex;
		gap: 8px;
	}

	.two > * {
		flex: 1;
	}

	:global(.desktop) .two > * {
		flex: none;
	}

	.link {
		min-height: 30px;
		color: var(--accent);
		font-weight: 500;
	}
</style>
