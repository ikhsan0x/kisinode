<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { formatClock, formatDay } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Permissions, SessionView } from '#lib/node/types.ts';
	import { openSessions } from '#lib/sessions.svelte.ts';
	import Panel from '#lib/desktop/Panel.svelte';
	import SessionTable from '#lib/desktop/security/SessionTable.svelte';
	import SitesPanel from '#lib/desktop/security/SitesPanel.svelte';
	import WalletPanel from '#lib/desktop/security/WalletPanel.svelte';
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as texts from '#lib/desktop/texts/security.ts';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Disclosure from '#lib/ui/Disclosure.svelte';
	import Page from '#lib/ui/Page.svelte';
	import SessionConfirm from '#lib/ui/SessionConfirm.svelte';
	import SessionEnd from '#lib/ui/SessionEnd.svelte';
	import SessionForm from '#lib/ui/SessionForm.svelte';

	const text = $derived(pick(texts));
	const sessions = openSessions();
	const from = $derived(app.status?.sessionsFrom);
	let ending = $state.raw<SessionView>();
	/** What the user is about to sign. */
	let request = $state.raw<{ permissions: Permissions; fee: string }>();

	function done() {
		request = ending = undefined;
		sessions.refresh();
	}
</script>

<Page title={text.title} wide>
	{#if app.status?.sessions}
		<div class="flow">
			<Panel title={t().sessions.title} flex="3 1 540px">
				{#snippet aside()}
					{#if sessions.list}<span class="muted small">{text.of(sessions.list.length)}</span>{/if}
				{/snippet}
				{#if sessions.list?.length}
					<SessionTable sessions={sessions.list} onend={(session) => (ending = session)} />
				{:else if sessions.list}
					<p>{text.none}</p>
				{/if}
				<div class="more">
					<Disclosure label={t().sessions.howTitle}><p>{t().sessions.how}</p></Disclosure>
					<Disclosure label={t().sessions.safeTitle}><p>{t().sessions.safe}</p></Disclosure>
				</div>
			</Panel>
			<Panel title={text.newSession} flex="1 1 280px">
				<SessionForm
					submit={text.start}
					onreview={(permissions, fee) => (request = { permissions, fee })}
				/>
			</Panel>
		</div>
	{:else if app.status}
		<Panel title={t().sessions.title}>
			<p class="muted">
				{from ? text.soon(formatDay(from, app.now), formatClock(from)) : text.unavailable}
			</p>
		</Panel>
	{/if}
	<div class="flow">
		<WalletPanel />
		<SitesPanel />
	</div>
</Page>

{#if request}
	<Dialog label={t().sessions.start} onclose={() => (request = undefined)}>
		<h2 class="title">{t().sessions.start}</h2>
		<SessionConfirm {...request} onstarted={done} />
	</Dialog>
{/if}

{#if ending}
	<SessionEnd session={ending} onclose={() => (ending = undefined)} onended={done} />
{/if}

<style>
	h2 {
		font-size: 20px;
	}

	.more {
		margin-top: 12px;
		border-top: 1px solid var(--line);
		color: var(--muted);
	}

	.more > :global(* + *) {
		border-top: 1px solid var(--line);
	}
</style>
