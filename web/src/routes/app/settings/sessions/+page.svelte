<script lang="ts">
	import { formatInteger } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Permissions, SessionView } from '#lib/node/types.ts';
	import { KEYS, openSessions, sessionName } from '#lib/sessions.svelte.ts';
	import { here } from '#lib/view.ts';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Disclosure from '#lib/ui/Disclosure.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Page from '#lib/ui/Page.svelte';
	import SessionConfirm from '#lib/ui/SessionConfirm.svelte';
	import SessionEnd from '#lib/ui/SessionEnd.svelte';
	import SessionFacts from '#lib/ui/SessionFacts.svelte';
	import SessionForm from '#lib/ui/SessionForm.svelte';

	const sessions = openSessions();
	let making = $state(false);
	let ending = $state.raw<SessionView>();
	/** What the user is about to sign. */
	let request = $state.raw<{ permissions: Permissions; fee: string }>();

	function done() {
		making = false;
		request = ending = undefined;
		sessions.refresh();
	}
</script>

<Page title={t().sessions.title} back={here('/settings')}>
	<p>{t().sessions.intro}</p>
	{#each sessions.list ?? [] as session (session.number)}
		<Group title={sessionName(session)}>
			<SessionFacts permissions={session} />
			<Fact label={t().sessions.used}>
				{t().sessions.usedOf(formatInteger(session.nextKey), formatInteger(KEYS))}
			</Fact>
			<button class="end" type="button" onclick={() => (ending = session)}>
				{t().sessions.end}
			</button>
		</Group>
	{:else}
		{#if sessions.list}<p class="muted">{t().sessions.none}</p>{/if}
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
			<SessionConfirm {...request} onstarted={done} />
		{:else}
			<SessionForm
				submit={t().send.review}
				onreview={(permissions, fee) => (request = { permissions, fee })}
			/>
		{/if}
	</Dialog>
{/if}

{#if ending}
	<SessionEnd session={ending} onclose={() => (ending = undefined)} onended={done} />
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
</style>
