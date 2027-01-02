<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { formatUntil } from '#lib/format.ts';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import type { Call, Key, SessionOffer } from '#lib/node/types.ts';
	import { payPrivately } from '#lib/requests.ts';
	import { RpcError, rpc } from '#lib/rpc.ts';
	import HideSwitch from './HideSwitch.svelte';
	import Unlock from './Unlock.svelte';

	interface Props {
		calls: Call[];
		/** What the user has seen. Nothing is signed if it costs much more by now. */
		fee: string;
		/** Signs without the password, if there is one. */
		session?: SessionOffer;
		/** Text of the button. */
		submit: string;
		/** Runs right before signing. Gives why nothing may be signed. */
		check?: () => Promise<string | null>;
		/** Gets the id of the transaction. */
		onsent: (id: string) => Promise<void>;
	}

	let { calls, fee, session, submit, check, onsent }: Props = $props();

	let busy = $state(false);
	let failure = $state('');
	/** Whether only validators may see it before it is in a block. */
	let hidden = $state(false);
	/** A new contract needs the node of this browser. A validator sends transactions by
	 * itself, which would get the same number. */
	const canHide = $derived(!!rpc.url && calls.every(({ to }) => to) && !app.status?.validator);

	async function unlock(key: Key) {
		failure = (await check?.()) ?? '';
		if (failure) return;
		if (hidden) {
			try {
				return await onsent(await payPrivately(key, calls, fee));
			} catch (error) {
				if (!(error instanceof RpcError)) throw error;
				// The node has refused it, in its own words
				failure = error.message;
				return;
			}
		}
		await onsent(await app.call('send', key, calls, fee));
	}

	async function sign({ number }: SessionOffer) {
		if (busy) return;
		busy = true;
		try {
			failure = (await check?.()) ?? '';
			if (failure) return;
			await onsent(await app.call('sendInSession', number, calls, fee));
		} catch (error) {
			failure = explain((error as Error).message);
			// The password always works
			session = undefined;
		} finally {
			busy = false;
		}
	}
</script>

{#if canHide}<HideSwitch bind:on={hidden} />{/if}
{#if failure}<p class="error" role="alert">{failure}</p>{/if}
{#if session && !hidden}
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
