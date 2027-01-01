<script lang="ts">
	/** Looks a name up, and registers it if it is free. */
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, formatCost, formatDay, fromUnits } from '#lib/format.ts';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import { GRACE_SECONDS, MOST_YEARS, fullName, isReserved, labelOf, priceOf } from '#lib/names.ts';
	import { recordOf, type NameRecord } from '#lib/nameService.ts';
	import type { Key } from '#lib/node/types.ts';
	import {
		addOwnName,
		costOf,
		discard,
		isExpired,
		newRegistration,
		register,
		registration,
		unfinished
	} from '#lib/registration.svelte.ts';
	import type { Registration } from '#lib/settings.svelte.ts';
	import AddressText from './AddressText.svelte';
	import Dialog from './Dialog.svelte';
	import Fact from './Fact.svelte';
	import Group from './Group.svelte';
	import Unlock from './Unlock.svelte';

	let typed = $state('');
	let years = $state(1);
	let failure = $state('');
	let found = $state.raw<NameRecord>();
	/** What a dialog asks the password for. */
	let asked = $state.raw<{ wanted: Registration; cost?: { rent: string; fees: string } }>();

	const busy = $derived(!!registration.step);
	const pending = $derived(unfinished().filter(({ label }) => !busy || label !== registration.label));
	const reserved = $derived(!!found && isReserved(found.label));

	async function search(event?: SubmitEvent) {
		event?.preventDefault();
		failure = '';
		found = undefined;
		const { label, problem } = labelOf(typed);
		if (problem) {
			failure = explain(problem);
			return;
		}
		try {
			found = await recordOf(label);
			if (found.owner === app.address) addOwnName(label);
		} catch (error) {
			failure = (error as Error).message;
		}
	}

	async function ask(label: string) {
		failure = '';
		try {
			const cost = await costOf(label, years);
			asked = { wanted: newRegistration(label, years), cost };
		} catch (error) {
			failure = (error as Error).message;
		}
	}

	async function start(key: Key) {
		const { wanted } = asked!;
		asked = undefined;
		// Goes on by itself, also on another page. What was found has changed afterwards
		void register(key, wanted).then(() => (found && registration.done ? search() : undefined));
	}
</script>

{#each pending as wanted (wanted.label)}
	{const name = $derived(fullName(wanted.label))}
	<div class="unfinished" role="status">
		<p>{isExpired(wanted) && !wanted.register ? t().names.expired(name) : t().names.unfinished(name)}</p>
		<div class="buttons">
			{#if !isExpired(wanted) || wanted.register}
				<button class="button" type="button" disabled={busy} onclick={() => (asked = { wanted })}>
					{t().names.goOn}
				</button>
			{/if}
			<button class="button quiet" type="button" disabled={busy} onclick={() => discard(wanted)}>
				{t().names.discard}
			</button>
		</div>
	</div>
{/each}

<form class="search" onsubmit={search}>
	<label class="label" for="name-search">{t().names.search}</label>
	<div>
		<input
			id="name-search"
			class="field"
			autocomplete="off"
			autocapitalize="off"
			spellcheck="false"
			placeholder={t().names.searchHint}
			bind:value={typed}
		/>
		<span class="muted" aria-hidden="true">.kisi</span>
		<button class="button" disabled={!typed.trim()}>{t().names.check}</button>
	</div>
</form>

<div role="status" class="result">
	{#if failure}<p class="error">{failure}</p>{/if}
	{#if registration.step === 'commit'}
		<p>{t().names.committing(fullName(registration.label!))}</p>
	{:else if registration.step === 'wait'}
		<p>{t().names.waiting(fullName(registration.label!))}</p>
	{:else if registration.step === 'register'}
		<p>{t().names.registering(fullName(registration.label!))}</p>
	{:else if registration.failure}
		<p class="error">{registration.failure}</p>
	{:else if registration.done && registration.done !== (found && fullName(found.label))}
		<p class="good">{t().names.done(registration.done)}</p>
	{/if}
</div>

{#if found}
	{const name = $derived(fullName(found!.label))}
	{#if reserved}
		<p>{t().names.reserved(name)}</p>
	{:else if found.owner === null}
		<p class="good">{t().names.available(name)}</p>
		<Group>
			<Fact label={t().names.rent}>
				{t().names.perYear(formatAmount(fromUnits(priceOf(found.label, 1))))}
			</Fact>
			<Fact label={t().names.years}>
				<select aria-label={t().names.years} bind:value={years}>
					{#each { length: MOST_YEARS }, i (i)}
						<option value={i + 1}>{t().names.yearCount(i + 1)}</option>
					{/each}
				</select>
			</Fact>
		</Group>
		<button class="button" type="button" disabled={busy || app.status?.syncing} onclick={() => ask(found!.label)}>
			{t().names.register}
		</button>
	{:else}
		<p>{found.owner === app.address ? t().names.yours(name) : t().names.taken(name)}</p>
		<Group>
			{#if found.target}
				<div class="who">
					<span class="muted">{t().names.leadsTo}</span>
					<AddressText address={found.target} />
				</div>
			{/if}
			{#if found.owner !== found.target}
				<div class="who">
					<span class="muted">{t().names.owner}</span>
					<AddressText address={found.owner} />
				</div>
			{/if}
			<Fact label={t().names.until}>{formatDay(found.end, app.now)}</Fact>
		</Group>
		{#if found.end <= app.now}
			<p class="small muted">{t().names.ended(formatDay(found.end + GRACE_SECONDS, app.now))}</p>
		{/if}
	{/if}
{/if}

{#if asked}
	{const name = $derived(fullName(asked!.wanted.label))}
	<Dialog label={t().names.registerTitle(name)} onclose={() => (asked = undefined)}>
		<h2 class="title">{t().names.registerTitle(name)}</h2>
		{#if asked.cost}
			<Group>
				<Fact label={t().names.years}>{t().names.yearCount(asked.wanted.years)}</Fact>
				<Fact label={t().names.rent}>{formatAmount(asked.cost.rent)} KISI</Fact>
				<Fact label={t().names.fees}>{formatCost(asked.cost.fees)} KISI</Fact>
				<div class="who">
					<span class="muted">{t().names.owner}</span>
					<AddressText address={app.address} />
				</div>
			</Group>
		{/if}
		<p class="small muted">{t().names.twoSteps}</p>
		<Unlock submit={t().names.register} working={t().send.working} onunlock={start} />
	</Dialog>
{/if}

<style>
	.search div {
		display: flex;
		align-items: center;
		gap: 8px;
	}

	.search input {
		flex: 1;
		min-width: 0;
	}

	.search .button {
		width: auto;
		padding: 0 18px;
	}

	.result:empty {
		display: none;
	}

	.good {
		color: var(--accent);
		font-weight: 600;
	}

	.unfinished {
		display: flex;
		flex-direction: column;
		gap: 10px;
		padding: 12px 14px;
		border-radius: 12px;
		background: var(--cell);
	}

	.buttons {
		display: flex;
		gap: 8px;
	}

	.buttons .button {
		flex: 1;
	}

	.who {
		display: flex;
		flex-direction: column;
		gap: 4px;
		padding: 10px 0;
	}

	select {
		min-height: 36px;
		padding: 0 8px;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--panel);
		color: var(--text);
		font: inherit;
	}

	h2 {
		font-size: 20px;
	}
</style>
