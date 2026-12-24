<script lang="ts">
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import {
		createPasskey,
		namePasskey,
		usePasskey,
		type Passkey,
		type PasskeyKind
	} from '#lib/passkey.ts';
	import { shortAddress } from '#lib/format.ts';
	import Icon from './Icon.svelte';

	interface Props {
		kind: PasskeyKind;
		submit: string;
		/** Returns the address of the wallet that the passkey belongs to. */
		oncreated: (passkey: Required<Passkey>) => Promise<string>;
	}

	let { kind, submit, oncreated }: Props = $props();

	let busy = $state(false);
	let failure = $state('');
	/** Some devices only reveal the secret when the passkey is used again, which
	 * needs another click. */
	let unfinished = $state.raw<{ id: Uint8Array<ArrayBuffer>; user: Uint8Array }>();

	async function create() {
		busy = true;
		failure = '';
		try {
			let user = unfinished?.user;
			let passkey: Passkey;
			if (unfinished) {
				passkey = await usePasskey(unfinished.id);
			} else {
				const created = await createPasskey(kind);
				({ user } = created);
				passkey = created;
			}
			const { id, secret } = passkey;
			if (!secret) {
				unfinished = { id, user: user! };
				return;
			}
			const address = await oncreated({ id, secret });
			namePasskey(user!, `Kisinode ${shortAddress(address)}`);
		} catch (error) {
			failure = explain((error as Error).message);
		} finally {
			busy = false;
		}
	}
</script>

{#if unfinished}<p role="status">{t().passkey.almost}</p>{/if}
{#if failure}<p class="error" role="alert">{failure}</p>{/if}
<button class="button" type="button" disabled={busy} onclick={create}>
	<Icon name="fingerprint" />
	{busy ? t().passkey.working : unfinished ? t().passkey.finish : submit}
</button>
