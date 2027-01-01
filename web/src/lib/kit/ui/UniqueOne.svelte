<script lang="ts">
	/** One unique token, and giving it away. */
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { nameOf, shortAddress, visible } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import type { Receiver } from '#lib/nameService.ts';
	import type { Call } from '#lib/node/types.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Execute from '#lib/ui/Execute.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Note from '#lib/ui/Note.svelte';
	import { here } from '#lib/view.ts';
	import { feeProblem, type Poor } from '../check.ts';
	import { ABIS, hexOf } from '../contracts.ts';
	import { linkToOpen } from '../list.ts';
	import * as common from '../texts/common.ts';
	import { fill } from '../texts/fill.ts';
	import * as unique from '../texts/unique.ts';
	import { collectionAt, giveCall } from '../tokens.ts';
	import { creatorOf, linkOf, ownerOf } from '../unique.ts';
	import Art from './Art.svelte';
	import Included from './Included.svelte';
	import PersonField from './PersonField.svelte';
	import PoorWarning from './PoorWarning.svelte';
	import Result from './Result.svelte';
	import Section from './Section.svelte';
	import TokensPage from './TokensPage.svelte';
	import Waiting from './Waiting.svelte';

	let { address, number }: { address: string; number: string } = $props();

	const text = $derived(pick(unique).unique);

	const found = latest(
		async () => {
			if (!/^\d{1,30}$/.test(number)) return null;
			const creator = await creatorOf(address).catch(() => null);
			const owner = creator && (await ownerOf(address, BigInt(number)));
			if (!creator || !owner) return null;
			const [{ name }, uri] = await Promise.all([collectionAt(address), linkOf(address, BigInt(number))]);
			return { creator, owner, name, uri };
		},
		{ timed: false }
	);

	let dialog = $state<'open' | 'give'>();
	let receiver = $state.raw<Receiver>();
	let review = $state.raw<{ call: Call; to: string; receiver: Receiver }>();
	let sent = $state.raw<{ id: string; to: string; name: string }>();
	let given = $state(false);
	let poor = $state.raw<Poor | null>(null);
	let failure = $state('');

	const person = (other: string) => (other === app.address ? pick(common).name.mine : nameOf(other));
	const full = $derived(`${found.value?.name} #${number}`);

	function give() {
		receiver = undefined;
		failure = '';
		poor = null;
		dialog = 'give';
	}

	async function check(event: SubmitEvent) {
		event.preventDefault();
		if (!receiver) return;
		const chosen = receiver;
		const { address: to, hex } = chosen;
		failure = '';
		poor = null;
		try {
			const call = giveCall(address, await hexOf(app.address), hex, BigInt(number));
			poor = await feeProblem([call], ABIS.KisiCollection);
			if (poor) return;
			review = { call, to, receiver: chosen };
			dialog = undefined;
		} catch (error) {
			const { message } = error as Error;
			failure = message.includes('ERC721InvalidReceiver') ? fill(text.cannot, shortAddress(to)) : message;
		}
	}

	async function onsent(id: string) {
		sent = { id, to: person(review!.to), name: found.value!.name };
		review = undefined;
	}
</script>

<TokensPage title={text.title} back={sent && !given ? undefined : '/tokens/unique'}>
	{#if sent && given}
		<Result kind="good" title={fill(text.given, `#${number}`, sent.to)}><p>{sent.name}</p></Result>
		<Included id={sent.id} />
	{:else if sent}
		<Waiting
			id={sent.id}
			title={fill(text.giving, `#${number}`, sent.to)}
			note={sent.name}
			ondone={() => (given = true)}
			onagain={() => (sent = undefined)}
		/>
	{:else if found.value}
		{const { name, creator, owner, uri } = $derived(found.value)}
		<section class="head">
			<Art seed="{address} {number}" size={96} />
			<div>
				<h2 class="title">{name}</h2>
				<p class="muted">{fill(text.number, number)} · {fill(text.madeBy, person(creator))}</p>
			</div>
		</section>
		<div class="buttons">
			{#if owner === app.address}
				<button class="button fit" type="button" onclick={give}><Icon name="up" />{text.give}</button>
			{/if}
			{#if uri}
				<button class="button quiet fit" type="button" onclick={() => (dialog = 'open')}>
					<Icon name="link" />{text.open}
				</button>
			{/if}
		</div>
		<Section title={t().transaction.details} rows>
			<Fact label={text.collection}>
				<a href="{here('/tokens/collection')}?a={address}">{name}</a>
			</Fact>
			<Fact label={text.owner}><span data-testid="owner">{person(owner)}</span></Fact>
			<Fact label={text.link}><span class="mono" data-testid="link">{visible(uri) || text.noLink}</span></Fact>
			<Fact label={pick(unique).collection.address}>
				<CopyButton text={address} label={shortAddress(address)} />
			</Fact>
		</Section>
		<Note icon="lock">{text.forever}</Note>
	{:else if found.value === null}
		<p class="muted" role="status">{text.notFound}</p>
	{/if}
</TokensPage>

{#if dialog === 'open' && found.value}
	{const { uri } = $derived(found.value)}
	{const link = $derived(linkToOpen(uri))}
	<Dialog label={text.open} onclose={() => (dialog = undefined)}>
		<h2 class="title">{text.open}</h2>
		<p class="card mono link">{link ?? visible(uri)}</p>
		<CopyButton text={uri} label={text.link} />
		<Note>{text.openWarn}</Note>
		{#if link}
			<a class="button" href={link} target="_blank" rel="noreferrer noopener">{text.open}</a>
		{:else}
			<Note>{text.cannotOpen}</Note>
		{/if}
		<button class="button quiet" type="button" onclick={() => (dialog = undefined)}>{t().common.cancel}</button>
	</Dialog>
{/if}

{#if dialog === 'give'}
	<Dialog label={fill(text.giveTitle, full)} onclose={() => dialog === 'give' && (dialog = undefined)}>
		<h2 class="title">{fill(text.giveTitle, full)}</h2>
		<form class="stack" onsubmit={check}>
			<PersonField label={t().send.to} bind:receiver without={[app.address]} />
			{#if receiver}
				<p class="small muted">{t().send.compare}</p>
				<Note>{text.giveText}</Note>
			{/if}
			{#if failure}<p class="error" role="alert">{failure}</p>{/if}
			{#if poor}<PoorWarning {poor} />{/if}
			<button class="button" disabled={!receiver || receiver.address === app.address}>{t().send.review}</button>
		</form>
	</Dialog>
{/if}

{#if review}
	<Execute
		title={fill(text.giveTitle, full)}
		submit={text.giveNow}
		steps={[review.call]}
		abi={ABIS.KisiCollection}
		final={t().send.final}
		people={[review.receiver]}
		stay
		onclose={() => (review = undefined)}
		{onsent}
	>
		<div class="card">
			<AddressText address={review.to} />
			<p class="small muted">{t().send.compare}</p>
		</div>
		<Group><Fact label={t().send.to}>{person(review.to)}</Fact></Group>
	</Execute>
{/if}

<style>
	.head {
		display: flex;
		align-items: center;
		gap: 14px;
	}

	.head > div {
		min-width: 0;
	}

	.title {
		font-size: 24px;
	}

	.buttons {
		display: flex;
		gap: 8px;
	}

	.link {
		overflow-wrap: anywhere;
	}

	a.button {
		text-decoration: none;
	}
</style>
