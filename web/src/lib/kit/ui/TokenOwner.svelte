<script lang="ts">
	/** On the page of a token: what whoever has made it can do. */
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { formatAmount, fromUnits, nameOf, shortAddress, toUnits } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import type { Receiver } from '#lib/nameService.ts';
	import type { Call, TokenView } from '#lib/node/types.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import Choice from '#lib/ui/Choice.svelte';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Execute from '#lib/ui/Execute.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Row from '#lib/ui/Row.svelte';
	import { readAmount } from '../amount.ts';
	import { feeProblem, type Poor } from '../check.ts';
	import { ABIS } from '../contracts.ts';
	import * as common from '../texts/common.ts';
	import { fill } from '../texts/fill.ts';
	import * as tokens from '../texts/tokens.ts';
	import { closeCall, isNoLimit, madeToken, mintMoreCall } from '../tokens.ts';
	import Field from './Field.svelte';
	import PersonField from './PersonField.svelte';
	import PoorWarning from './PoorWarning.svelte';
	import Section from './Section.svelte';
	import Waiting from './Waiting.svelte';
	import Warning from './Warning.svelte';

	let { token }: { token: TokenView } = $props();

	const text = $derived(pick(tokens).own);
	const create = $derived(pick(tokens).create);
	const made = latest(() => madeToken(token.address).catch(() => null), { timed: false });

	let dialog = $state<'more' | 'stop'>();
	let amount = $state('');
	let who = $state<'me' | 'other'>('me');
	let other = $state.raw<Receiver>();
	let agreed = $state(false);
	let review = $state.raw<{ call: Call; to: string; shown: string; receiver?: Receiver }>();
	let sent = $state.raw<{ id: string; title: string; note: string }>();
	let poor = $state.raw<Poor | null>(null);
	let failure = $state('');

	const shown = (units: bigint) => `${formatAmount(fromUnits(units, token.decimals), token.decimals)} ${token.symbol}`;
	const left = $derived(made.value && !isNoLimit(made.value.cap) ? made.value.cap - made.value.supply : undefined);
	const units = $derived.by(() => {
		const typed = readAmount(amount);
		try {
			return typed === null ? null : toUnits(typed, token.decimals);
		} catch {
			return null;
		}
	});
	const error = $derived(
		!units
			? create.errNumber
			: left !== undefined && units > left
				? fill(text.over, shown(units - left))
				: undefined
	);
	const target = $derived(who === 'me' ? app.address : other?.address);
	const closing = $derived(dialog === 'stop');

	function open(which: 'more' | 'stop') {
		amount = failure = '';
		who = 'me';
		agreed = false;
		poor = null;
		dialog = which;
	}

	async function check(event: SubmitEvent) {
		event.preventDefault();
		if (error || !units || !target) return;
		const receiver = who === 'other' ? other : undefined;
		failure = '';
		poor = null;
		try {
			const call = await mintMoreCall(token.address, receiver?.address ?? app.address, units);
			poor = await feeProblem([call], ABIS.KisiToken);
			if (poor) return;
			review = { call, to: receiver?.address ?? app.address, shown: shown(units), receiver };
			dialog = undefined;
		} catch (caught) {
			failure = (caught as Error).message;
		}
	}

	async function onsent(id: string) {
		sent = review
			? { id, title: `+${review.shown}`, note: fill(text.makeMoreTitle, token.symbol) }
			: { id, title: text.stop, note: token.symbol };
		review = dialog = undefined;
	}
</script>

{#if sent}
	<Waiting id={sent.id} title={sent.title} note={sent.note} ondone={() => (sent = undefined)} onagain={() => (sent = undefined)} />
{:else if made.value}
	{const { owner, mine, supply } = $derived(made.value)}
	<Section title={mine ? text.yours : text.mayMake} rows>
		<Fact label={text.exist}><span data-testid="supply">{shown(supply)}</span></Fact>
		{#if !owner}
			<Fact label={create.later}>{create.never}</Fact>
		{:else}
			{#if left !== undefined}<Fact label={text.left}>{shown(left)}</Fact>{/if}
			<Fact label={create.who}>{owner === app.address ? create.onlyMe : nameOf(owner)}</Fact>
		{/if}
		<Fact label={create.address}>
			<CopyButton text={token.address} label={shortAddress(token.address)} />
		</Fact>
	</Section>
	{#if !owner}
		<Note icon="lock">{text.closed}</Note>
	{:else if owner === app.address}
		<Group>
			<Row icon="plus" label={text.makeMore} onclick={() => open('more')} />
			<Row icon="lock" label={text.stop} note={text.stopNote} onclick={() => open('stop')} />
		</Group>
	{/if}
{/if}

{#if dialog === 'more'}
	<Dialog label={fill(text.makeMoreTitle, token.symbol)} onclose={() => dialog === 'more' && (dialog = undefined)}>
		<h2 class="title">{fill(text.makeMoreTitle, token.symbol)}</h2>
		<form class="stack" novalidate onsubmit={check}>
			<Field
				label={t().send.amount}
				inputmode="decimal"
				hint={left === undefined ? undefined : `${text.left}: ${shown(left)}`}
				bind:value={amount}
				{error}
			/>
			<div>
				<p class="label">{text.for}</p>
				<Choice
					label={text.for}
					value={who}
					onchange={(value) => (who = value)}
					options={[
						{ value: 'me', label: pick(common).name.mine },
						{ value: 'other', label: create.other }
					]}
				/>
			</div>
			{#if who === 'other'}<PersonField label={create.other} bind:receiver={other} />{/if}
			{#if failure}<p class="error" role="alert">{failure}</p>{/if}
			{#if poor}<PoorWarning {poor} />{/if}
			<button class="button" disabled={!!error || !target}>{t().send.review}</button>
		</form>
	</Dialog>
{/if}

{#if review || closing}
	<Execute
		title={closing ? fill(text.stopTitle, token.symbol) : fill(text.makeMoreTitle, token.symbol)}
		submit={closing ? text.stop : text.makeMore}
		steps={review ? [review.call] : [closeCall(token.address)]}
		abi={ABIS.KisiToken}
		people={review?.receiver && [review.receiver]}
		check={closing ? async () => (agreed ? null : text.stopCheck) : undefined}
		stay
		onclose={() => (review = dialog = undefined)}
		{onsent}
	>
		{#if review}
			{#if review.to !== app.address}<div class="card"><AddressText address={review.to} /></div>{/if}
			<Group>
				<Fact label={t().send.amount}>{review.shown}</Fact>
				<Fact label={text.for}>{review.to === app.address ? pick(common).name.mine : nameOf(review.to)}</Fact>
			</Group>
		{:else}
			<Warning title={t().send.final} agree={text.stopCheck} bind:agreed>
				<p>{text.stopText}</p>
			</Warning>
		{/if}
	</Execute>
{/if}
