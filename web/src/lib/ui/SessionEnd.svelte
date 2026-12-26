<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, formatUntil } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Key, SessionView } from '#lib/node/types.ts';
	import Dialog from './Dialog.svelte';
	import Note from './Note.svelte';
	import Unlock from './Unlock.svelte';

	interface Props {
		session: SessionView;
		onclose: () => void;
		onended: () => void;
	}

	let { session, onclose, onended }: Props = $props();

	async function end(key: Key) {
		await app.call('closeSession', key, session.number);
		onended();
	}
</script>

<Dialog label={t().sessions.end} {onclose}>
	<h2 class="title">{t().sessions.end}</h2>
	<p>{t().sessions.endText(formatAmount(session.limit), formatUntil(session.expires, app.now))}</p>
	{#if app.status?.peers === 0}<Note>{t().send.offline}</Note>{/if}
	<Unlock submit={t().sessions.end} working={t().send.working} onunlock={end} />
</Dialog>

<style>
	h2 {
		font-size: 20px;
	}
</style>
