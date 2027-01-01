<script lang="ts">
	/** The last look at some payments before they are signed. */
	import { goto } from '$app/navigation';
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, formatCost, fromUnits, nameOf, symbolOf, toUnits } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { sumOf, type Asset } from '#lib/many.ts';
	import { changedSince, rememberPaid } from '#lib/nameService.ts';
	import type { Call, SessionOffer } from '#lib/node/types.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import Approve from '#lib/ui/Approve.svelte';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import NameCheck from '#lib/ui/NameCheck.svelte';
	import Note from '#lib/ui/Note.svelte';
	import { here } from '#lib/view.ts';
	import type { Payee } from './payees.ts';
	import { pick } from './texts/index.ts';
	import * as texts from './texts/wallet.ts';

	interface Props {
		payees: Payee[];
		/** What pays all of them. */
		calls: Call[];
		/** A token, or else KISI. */
		asset: Asset;
		fee: string;
		session?: SessionOffer;
		onclose: () => void;
	}

	let { payees, calls, asset, fee, session, onclose }: Props = $props();

	const text = $derived(pick(texts).send);
	const symbol = $derived(asset ? symbolOf(asset) : 'KISI');
	const sum = $derived(sumOf(payees, asset));
	const total = $derived(asset ? toUnits(fee) : sum + toUnits(fee));
	const left = $derived(toUnits(app.status?.available ?? '0') - total);
	let namesSeen = $state(false);

	const stillThere = () => changedSince(payees);

	async function sent(id: string) {
		rememberPaid(payees);
		await goto(`${here('/transaction')}?id=${id}`, { replaceState: true });
	}
</script>

<Dialog label={text.review} {onclose}>
	<h2 class="title">{text.reviewTitle(payees.length)}</h2>
	<Group>
		{#each payees as { address, amount, name }, i (i)}
			<div class="payee">
				<p class="numeric">
					<b>{name ?? nameOf(address)}</b>
					<b>{formatAmount(amount, 18)} {symbol}</b>
				</p>
				<AddressText {address} />
			</div>
		{/each}
	</Group>
	<p class="small muted">{t().send.compare}</p>
	<Group>
		{#if asset}
			<Fact label={t().token.contract}><AddressText address={asset.address} /></Fact>
			<Fact label={t().send.total}>{formatAmount(fromUnits(sum, asset.decimals), 18)} {symbol}</Fact>
			<Fact label={t().send.fee}>{t().send.about(formatCost(fee))}</Fact>
		{:else}
			<Fact label={t().send.fee}>{t().send.about(formatCost(fee))}</Fact>
			<Fact label={t().send.total}>{formatCost(fromUnits(total))} KISI</Fact>
		{/if}
		<Fact label={t().send.remaining}>{formatAmount(fromUnits(left < 0n ? 0n : left))} KISI</Fact>
	</Group>
	{#if app.status?.peers === 0}<Note>{t().send.offline}</Note>{/if}
	<NameCheck payments={payees} bind:ok={namesSeen} />
	{#if namesSeen}
		<Approve {calls} {fee} {session} submit={t().send.confirm} check={stillThere} onsent={sent} />
	{/if}
	<p class="small muted final">{t().send.final}</p>
</Dialog>

<style>
	h2 {
		font-size: 20px;
	}

	.payee {
		padding: 12px 0;
	}

	.payee p {
		display: flex;
		justify-content: space-between;
		gap: 16px;
		margin-bottom: 4px;
		overflow-wrap: anywhere;
	}

	/* On one line */
	.payee :global(.address) {
		gap: 2px 8px;
		font-size: 14.5px;
	}

	b {
		font-weight: 600;
	}

	.final {
		text-align: center;
	}
</style>
