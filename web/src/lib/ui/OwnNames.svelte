<script lang="ts">
	/** The names of the wallet, and what can be done with them. */
	import { app } from '#lib/app.svelte.ts';
	import { readReceiver } from '#lib/contacts.ts';
	import { formatAmount, formatDay, fromUnits } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import { GRACE_SECONDS, MOST_YEARS, NAMES_ABI, callData, fullName, priceOf, wordOf } from '#lib/names.ts';
	import { hexOf, ownNames, type OwnName, type Receiver } from '#lib/nameService.ts';
	import { KISI_NAMES } from '#lib/system.ts';
	import AddressText from './AddressText.svelte';
	import Dialog from './Dialog.svelte';
	import Execute from './Execute.svelte';
	import Fact from './Fact.svelte';
	import Group from './Group.svelte';

	type Kind = 'renew' | 'target' | 'transfer' | 'primary';

	const names = latest(ownNames, { timed: false });

	let asked = $state.raw<{ kind: Kind; name: OwnName }>();
	let years = $state(1);
	let typed = $state('');
	let failure = $state('');
	/** The call that is about to be signed. */
	let call = $state.raw<{ input: string; value: string; receiver?: Receiver }>();

	const titles = $derived({
		renew: t().names.renewTitle,
		target: t().names.changeTitle,
		transfer: t().names.transferTitle,
		primary: (name: string) => (asked?.name.primary ? t().names.removePrimary : t().names.makePrimary)
	});

	function open(kind: Kind, name: OwnName) {
		asked = { kind, name };
		years = 1;
		typed = kind === 'target' ? (name.target ?? app.address) : '';
		failure = '';
		call = undefined;
		if (kind === 'primary') {
			const word = name.primary ? wordOf('') : wordOf(name.label);
			call = { input: callData('setPrimary', [word]), value: '0' };
		}
	}

	function close() {
		asked = call = undefined;
	}

	async function next(event: SubmitEvent) {
		event.preventDefault();
		const { kind, name } = asked!;
		failure = '';
		try {
			if (kind === 'renew') {
				const value = fromUnits(priceOf(name.label, years));
				call = { input: callData('renew', [wordOf(name.label), years]), value };
				return;
			}
			const receiver = await readReceiver(typed);
			const { address } = receiver;
			const method = kind === 'target' ? 'setTarget' : 'transfer';
			const input = callData(method, [wordOf(name.label), await hexOf(address)]);
			call = { input, value: '0', receiver };
		} catch (error) {
			failure = (error as Error).message;
		}
	}
</script>

{#each names.value ?? [] as name (name.label)}
	{const full = $derived(fullName(name.label))}
	{const ended = $derived(name.end <= app.now)}
	<section class="name" aria-label={full}>
		<h3>{full}</h3>
		<p class={['small', ended ? 'error' : 'muted']}>
			{ended
				? t().names.ended(formatDay(name.end + GRACE_SECONDS, app.now))
				: `${t().names.until} ${formatDay(name.end, app.now)}`}
		</p>
		{#if name.target}
			<p class="small muted">{t().names.leadsTo}</p>
			<AddressText address={name.target} />
		{/if}
		{#if name.primary}<p class="small primary">{t().names.isPrimary}</p>{/if}
		<div class="actions">
			<button type="button" onclick={() => open('renew', name)}>{t().names.renew}</button>
			{#if !ended}
				<button type="button" onclick={() => open('target', name)}>{t().names.change}</button>
				{#if name.target === app.address}
					<button type="button" onclick={() => open('primary', name)}>
						{name.primary ? t().names.removePrimary : t().names.makePrimary}
					</button>
				{/if}
				<button type="button" onclick={() => open('transfer', name)}>{t().names.transfer}</button>
			{/if}
		</div>
	</section>
{:else}
	{#if names.value}<p class="muted">{t().names.none}</p>{/if}
{/each}
<p class="small muted">{t().names.add}</p>

{#if asked && call}
	{const full = $derived(fullName(asked!.name.label))}
	<Execute
		title={titles[asked.kind](full)}
		submit={t().send.confirm}
		to={KISI_NAMES}
		value={call.value}
		input={call.input}
		abi={NAMES_ABI}
		returns
		people={call.receiver && [call.receiver]}
		onclose={close}
	>
		<Group>
			<Fact label={t().names.primary}>{full}</Fact>
			{#if asked.kind === 'renew'}
				<Fact label={t().names.years}>{t().names.yearCount(years)}</Fact>
			{/if}
		</Group>
		{#if call.receiver}
			<div>
				<p class="small muted">
					{asked.kind === 'target' ? t().names.leadsTo : t().names.newOwner}
				</p>
				{#if call.receiver.name}<p>{call.receiver.name}</p>{/if}
				<AddressText address={call.receiver.address} />
			</div>
		{/if}
		{#if asked.kind === 'transfer'}<p class="error">{t().names.transferWarning}</p>{/if}
	</Execute>
{:else if asked && asked.kind !== 'primary'}
	{const full = $derived(fullName(asked!.name.label))}
	<Dialog label={titles[asked.kind](full)} onclose={close}>
		<h2 class="title">{titles[asked.kind](full)}</h2>
		<form class="stack" onsubmit={next}>
			{#if asked.kind === 'renew'}
				<div>
					<label class="label" for="name-years">{t().names.years}</label>
					<select id="name-years" class="field" bind:value={years}>
						{#each { length: MOST_YEARS }, i (i)}
							<option value={i + 1}>
								{t().names.yearCount(i + 1)} · {formatAmount(fromUnits(priceOf(asked.name.label, i + 1)))} KISI
							</option>
						{/each}
					</select>
				</div>
			{:else}
				<div>
					<label class="label" for="name-address">
						{asked.kind === 'target' ? t().names.target : t().names.newOwner}
					</label>
					<input
						id="name-address"
						class="field"
						required
						autocomplete="off"
						autocapitalize="off"
						spellcheck="false"
						bind:value={typed}
					/>
					{#if asked.kind === 'target'}<p class="small muted">{t().names.targetHint}</p>{/if}
					{#if asked.kind === 'transfer'}<p class="small error">{t().names.transferWarning}</p>{/if}
				</div>
			{/if}
			{#if failure}<p class="error" role="alert">{failure}</p>{/if}
			<button class="button">{t().names.continue}</button>
		</form>
	</Dialog>
{/if}

<style>
	.name {
		display: flex;
		flex-direction: column;
		gap: 4px;
		padding-bottom: 12px;
		border-bottom: 1px solid var(--line);
	}

	h3 {
		margin: 0;
		overflow-wrap: anywhere;
		font-size: 18px;
	}

	.primary {
		color: var(--accent);
		font-weight: 600;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
		margin-top: 6px;
	}

	.actions button {
		min-height: 38px;
		padding: 0 14px;
		border-radius: 9px;
		background: var(--cell);
		font-size: 14px;
		font-weight: 500;
	}

	h2 {
		font-size: 20px;
	}

	select {
		width: 100%;
	}
</style>
