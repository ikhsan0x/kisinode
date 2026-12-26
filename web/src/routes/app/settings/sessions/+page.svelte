<script lang="ts">
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import {
		cleanAmount,
		formatAmount,
		formatCost,
		formatInteger,
		formatUntil,
		parseAmount,
		toUnits
	} from '#lib/format.ts';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import type { Key, Permissions, SessionView } from '#lib/node/types.ts';
	import Choice from '#lib/ui/Choice.svelte';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Disclosure from '#lib/ui/Disclosure.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import SessionFacts from '#lib/ui/SessionFacts.svelte';
	import Unlock from '#lib/ui/Unlock.svelte';

	/** How many transactions the keys of one session can sign. */
	const KEYS = 256;
	const LENGTHS = { hour: 3_600, day: 86_400, week: 7 * 86_400 - 600 };

	let open = $state.raw<SessionView[]>();
	let making = $state(false);
	let ending = $state.raw<SessionView>();
	let length = $state<keyof typeof LENGTHS>('hour');
	let typed = $state('10');
	/** What the user is about to sign. */
	let request = $state.raw<Permissions>();
	let fee = $state('');
	let failure = $state('');

	const amount = $derived(parseAmount(typed));
	const ready = $derived(amount !== null && toUnits(amount) > 0n);
	const height = $derived(app.status?.height);

	$effect(() => {
		void height;
		void app.history;
		refresh();
	});

	function refresh() {
		app.call('sessions').then((sessions) => (open = sessions), () => (open = []));
	}

	async function review(event: SubmitEvent) {
		event.preventDefault();
		if (amount === null) return;
		failure = '';
		const permissions: Permissions = {
			expires: Math.floor(Date.now() / 1000) + LENGTHS[length],
			limit: amount,
			payments: true,
			targets: []
		};
		try {
			fee = await app.call('quoteSession', permissions);
			request = permissions;
		} catch (error) {
			failure = explain((error as Error).message);
		}
	}

	async function start(key: Key) {
		await app.call('openSession', key, request!);
		making = false;
		request = undefined;
		refresh();
	}

	async function end(key: Key) {
		await app.call('closeSession', key, ending!.number);
		ending = undefined;
		refresh();
	}

	const nameOf = ({ name, here }: SessionView) =>
		name ?? (here ? t().sessions.own : t().sessions.elsewhere);
</script>

<Page title={t().sessions.title} back={resolve('/app/settings')}>
	<p>{t().sessions.intro}</p>
	{#each open ?? [] as session (session.number)}
		<Group title={nameOf(session)}>
			<SessionFacts permissions={session} />
			<Fact label={t().sessions.used}>
				{t().sessions.usedOf(formatInteger(session.nextKey), formatInteger(KEYS))}
			</Fact>
			<button class="end" type="button" onclick={() => (ending = session)}>
				{t().sessions.end}
			</button>
		</Group>
	{:else}
		{#if open}<p class="muted">{t().sessions.none}</p>{/if}
	{/each}
	<button class="button" type="button" onclick={() => (making = true)}>{t().sessions.start}</button>
	<Group>
		<Disclosure label={t().sessions.howTitle}><p>{t().sessions.how}</p></Disclosure>
		<Disclosure label={t().sessions.safeTitle}><p>{t().sessions.safe}</p></Disclosure>
	</Group>
</Page>

{#if making}
	<Dialog
		label={t().sessions.start}
		onclose={() => {
			making = false;
			request = undefined;
		}}
	>
		<h2 class="title">{t().sessions.start}</h2>
		{#if request}
			<Group>
				<SessionFacts permissions={request} />
				<Fact label={t().send.fee}>{t().send.about(formatCost(fee))}</Fact>
			</Group>
			<Unlock submit={t().sessions.confirm} working={t().send.working} onunlock={start} />
		{:else}
			<form class="stack" onsubmit={review}>
				<div class="stack-small">
					<span class="label">{t().sessions.length}</span>
					<Choice
						label={t().sessions.length}
						value={length}
						onchange={(value) => (length = value)}
						options={[
							{ value: 'hour', label: t().sessions.hour },
							{ value: 'day', label: t().sessions.day },
							{ value: 'week', label: t().sessions.week }
						]}
					/>
				</div>
				<div>
					<label class="label" for="limit">{t().sessions.limit}</label>
					<input
						id="limit"
						class="field"
						inputmode="decimal"
						autocomplete="off"
						value={typed}
						oninput={(event) => {
							typed = cleanAmount(event.currentTarget.value);
							event.currentTarget.value = typed;
						}}
					/>
					<p class="small muted">{t().sessions.limitNote}</p>
				</div>
				{#if failure}<p class="error" role="alert">{failure}</p>{/if}
				<button class="button" disabled={!ready}>{t().send.review}</button>
			</form>
		{/if}
	</Dialog>
{/if}

{#if ending}
	<Dialog label={t().sessions.end} onclose={() => (ending = undefined)}>
		<h2 class="title">{t().sessions.end}</h2>
		<p>{t().sessions.endText(formatAmount(ending.limit), formatUntil(ending.expires, app.now))}</p>
		{#if app.status?.peers === 0}<Note>{t().send.offline}</Note>{/if}
		<Unlock submit={t().sessions.end} working={t().send.working} onunlock={end} />
	</Dialog>
{/if}

<style>
	h2 {
		font-size: 20px;
	}

	.end {
		width: 100%;
		min-height: 46px;
		color: var(--accent);
		font-weight: 500;
		text-align: left;
	}

	.stack-small {
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
</style>
