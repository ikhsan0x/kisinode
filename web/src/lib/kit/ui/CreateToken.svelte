<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { formatAmount } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Receiver } from '#lib/nameService.ts';
	import type { TokenView } from '#lib/node/types.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import Choice from '#lib/ui/Choice.svelte';
	import Disclosure from '#lib/ui/Disclosure.svelte';
	import Execute from '#lib/ui/Execute.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Radio from '#lib/ui/Radio.svelte';
	import ShareButtons from '#lib/ui/ShareButtons.svelte';
	import { here, isDesktop } from '#lib/view.ts';
	import { readAmount } from '../amount.ts';
	import { feeProblem, type Poor } from '../check.ts';
	import { ABIS } from '../contracts.ts';
	import * as common from '../texts/common.ts';
	import { fill } from '../texts/fill.ts';
	import * as tokens from '../texts/tokens.ts';
	import { isGoodName, isGoodSymbol, planToken, problemsOf, type NewToken, type Planned } from '../tokens.ts';
	import Field from './Field.svelte';
	import FormPanel from './FormPanel.svelte';
	import PersonField from './PersonField.svelte';
	import PoorWarning from './PoorWarning.svelte';
	import Result from './Result.svelte';
	import Section from './Section.svelte';
	import Split from './Split.svelte';
	import TokensPage from './TokensPage.svelte';
	import Waiting from './Waiting.svelte';

	const text = $derived(pick(tokens).create);

	let name = $state('');
	let symbol = $state('');
	let amount = $state('');
	let later = $state<'never' | 'can'>('never');
	let most = $state('');
	let who = $state<'me' | 'other'>('me');
	let other = $state.raw<Receiver>();
	let places = $state('18');

	let review = $state.raw<Planned & { token: NewToken; owner?: Receiver }>();
	let sent = $state.raw<{ id: string; address: string; symbol: string; amount: string }>();
	let done = $state.raw<TokenView>();
	let poor = $state.raw<Poor | null>(null);
	let failure = $state('');

	const more = $derived(later === 'can');
	const supply = $derived(readAmount(amount));
	const cap = $derived(readAmount(most));
	const owner = $derived(who === 'me' ? app.address : other?.address);
	const token: NewToken = $derived({
		name,
		symbol,
		decimals: /^\d{1,2}$/.test(places.trim()) ? Number(places) : -1,
		// Nothing that cannot be read passes as a number
		supply: supply ?? '?',
		owner: more ? (owner ?? app.address) : undefined,
		cap: more ? (cap ?? '?') : undefined
	});
	const problems = $derived(problemsOf(token));
	const ready = $derived(problems.length === 0 && !(more && !owner) && !!app.status && !app.status.syncing);

	const shownSupply = $derived(supply === null ? null : formatAmount(supply, 18));
	const fixed = $derived(shownSupply === null ? '' : `${shownSupply} ${symbol.trim()}`);
	const errors = $derived({
		name: isGoodName(name) ? undefined : name.trim() ? text.errNameLong : text.errName,
		symbol: isGoodSymbol(symbol) ? undefined : text.errSymbol,
		supply: !problems.includes('supply') ? undefined : supply === '0' ? text.errNone : text.errNumber,
		cap: !problems.includes('cap') ? undefined : cap === null || shownSupply === null ? text.errNumber : fill(text.errMost, shownSupply),
		places: problems.includes('decimals') ? text.errDecimals : undefined
	});

	async function check() {
		if (!ready) return;
		failure = '';
		poor = null;
		const wanted = token;
		const receiver = more && who === 'other' ? other : undefined;
		try {
			const planned = await planToken(wanted);
			poor = await feeProblem([planned.call], ABIS.KisiFactory);
			if (!poor) review = { ...planned, token: wanted, owner: receiver };
		} catch (error) {
			failure = (error as Error).message;
		}
	}

	async function onsent(id: string) {
		const { address, token } = review!;
		settings.saveContract({ address, name: token.name.trim(), abi: ABIS.KisiToken });
		sent = { id, address, symbol: token.symbol.trim(), amount: formatAmount(token.supply, 18) };
		review = undefined;
	}

	/** Reads it from its address before it is called ready. */
	async function included() {
		done = (await app.call('account', sent!.address)).token ?? undefined;
	}

	function again() {
		settings.removeContract(sent!.address);
		sent = undefined;
	}

	function another() {
		sent = done = undefined;
		name = symbol = amount = most = '';
		later = 'never';
	}
</script>

<TokensPage title={text.create} back={sent && !done ? undefined : '/more'} tabs={!sent} wide={!sent}>
	{#if sent && done}
		<Result kind="good" title={fill(text.done, done.symbol)}>
			<p>{fill(text.doneText, `${sent.amount} ${done.symbol}`)}</p>
		</Result>
		<Section title={text.address}>
			<AddressText address={sent.address} />
			<p class="small muted">{fill(text.addressNote, done.symbol)}</p>
			<ShareButtons text={sent.address} />
		</Section>
		<div class="stack buttons">
			<a class="button quiet fit" href="{here('/token')}?a={sent.address}">{fill(text.first, done.symbol)}</a>
			<button class="button quiet fit" type="button" onclick={another}>{text.another}</button>
		</div>
	{:else if sent}
		<Waiting
			id={sent.id}
			title={fill(text.waiting, sent.symbol)}
			note={text.create}
			ondone={included}
			onagain={again}
		/>
	{:else}
		<Split>
			<FormPanel title={isDesktop() ? text.create : undefined} onsubmit={check}>
				<Field label={text.name} placeholder="Kopi Susu" bind:value={name} error={errors.name} />
				<Field
					label={text.symbol}
					placeholder="KOPI"
					autocapitalize="characters"
					hint={text.symbolHint}
					bind:value={symbol}
					error={errors.symbol}
				/>
				<Field
					label={text.amount}
					placeholder="1000000"
					inputmode="numeric"
					hint={text.amountHint}
					bind:value={amount}
					error={errors.supply}
				/>
				<Radio
					title={text.later}
					value={later}
					onchange={(value) => (later = value)}
					options={[
						{ value: 'never', label: text.never, note: fixed ? fill(text.neverNote, fixed) : text.neverShort },
						{ value: 'can', label: text.can, note: text.canNote }
					]}
				/>
				{#if more}
					<Field
						label={text.most}
						inputmode="numeric"
						hint={text.mostHint}
						bind:value={most}
						error={errors.cap}
					/>
					<div>
						<p class="label">{text.who}</p>
						<Choice
							label={text.who}
							value={who}
							onchange={(value) => (who = value)}
							options={[
								{ value: 'me', label: text.onlyMe },
								{ value: 'other', label: text.other }
							]}
						/>
					</div>
					{#if who === 'other'}
						<div>
							<PersonField label={text.other} bind:receiver={other} />
							<p class="small muted">{text.otherHint}</p>
						</div>
					{/if}
				{/if}
				<div class="more">
					<Disclosure label={text.more}>
						<Field
							label={text.decimals}
							inputmode="numeric"
							hint={text.decimalsHint}
							bind:value={places}
							error={errors.places}
						/>
					</Disclosure>
				</div>
				{#if failure}<p class="error" role="alert">{failure}</p>{/if}
				{#if poor}<PoorWarning {poor} />{/if}
				<button class="button fit" disabled={!ready}>{t().send.review}</button>
			</FormPanel>
			{#snippet side()}
				{#if isDesktop()}
					<Section title={text.get} rows>
						<Fact label={text.amount}>{fixed || '–'}</Fact>
						<Fact label={text.belongs}>{pick(common).name.mine}</Fact>
						<Fact label={text.later}>{more ? text.can : text.never}</Fact>
						<Fact label={text.change}>{text.fixed}</Fact>
					</Section>
				{/if}
				<Note>{text.same}</Note>
				<Note icon="coin">{text.noValue}</Note>
			{/snippet}
		</Split>
	{/if}
</TokensPage>

{#if review}
	{const { token } = $derived(review)}
	<Execute
		title={fill(text.reviewTitle, token.symbol.trim())}
		submit={text.now}
		steps={[review.call]}
		abi={ABIS.KisiFactory}
		final={text.reviewFinal}
		people={review.owner && [review.owner]}
		stay
		onclose={() => (review = undefined)}
		{onsent}
	>
		<Group>
			<Fact label={text.name}>{token.name.trim()}</Fact>
			<Fact label={text.amount}>{formatAmount(token.supply, 18)} {token.symbol.trim()}</Fact>
			<Fact label={text.most}>{formatAmount(token.cap ?? token.supply, 18)} {token.symbol.trim()}</Fact>
			<Fact label={text.who}>
				{!token.owner ? text.nobody : token.owner === app.address ? text.onlyMe : text.other}
			</Fact>
		</Group>
		{#if token.owner && token.owner !== app.address}
			<div class="card"><AddressText address={token.owner} /></div>
		{/if}
	</Execute>
{/if}

<style>
	.more {
		padding: 0 14px;
		border-radius: 12px;
		background: var(--panel);
		box-shadow: inset 0 0 0 1px var(--rim);
	}

	:global(.desktop) .more {
		border: 1px solid var(--line);
		background: var(--ground);
	}

	a.button {
		text-decoration: none;
	}

	:global(.desktop) .buttons {
		flex-direction: row;
	}

	:global(.desktop) .button.fit {
		align-self: flex-start;
	}
</style>
