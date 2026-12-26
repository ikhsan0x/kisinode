<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { formatUntil } from '#lib/format.ts';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import type { Call, Key, SessionOffer } from '#lib/node/types.ts';
	import Unlock from './Unlock.svelte';

	interface Props {
		calls: Call[];
		/** Signs without the password, if there is one. */
		session?: SessionOffer;
		/** Text of the button. */
		submit: string;
		/** Gets the id of the transaction. */
		onsent: (id: string) => Promise<void>;
	}

	let { calls, session, submit, onsent }: Props = $props();

	let busy = $state(false);
	let failure = $state('');

	async function unlock(key: Key) {
		await onsent(await app.call('send', key, calls));
	}

	async function sign({ number }: SessionOffer) {
		if (busy) return;
		busy = true;
		try {
			await onsent(await app.call('sendInSession', number, calls));
		} catch (error) {
			failure = explain((error as Error).message);
			// The password always works
			session = undefined;
		} finally {
			busy = false;
		}
	}
</script>

{#if failure}<p class="error" role="alert">{failure}</p>{/if}
{#if session}
	<div class="stack" data-testid="session">
		<button class="button" type="button" disabled={busy} onclick={() => sign(session!)}>
			{busy ? t().send.working : submit}
		</button>
		<p class="small muted">{t().sessions.signs(formatUntil(session.expires, app.now))}</p>
	</div>
{:else}
	<Unlock {submit} working={t().send.working} onunlock={unlock} />
{/if}

<style>
	p.small {
		text-align: center;
	}
</style>
