<script lang="ts">
	import { hashMessage, type Hex } from 'viem';
	import { app } from '#lib/app.svelte.ts';
	import { formatInteger } from '#lib/format.ts';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import * as texts from '../texts/developer.ts';
	import { pick } from '../texts/index.ts';

	/** The same rules as in `sdk/src/verify.ts`. */
	const ACCOUNT_SIGNATURE = '0x0000000000000000000000000000000000004b02';
	const SIGNATURE_LENGTH = 2_420;
	const PUBLIC_KEY_LENGTH = 1_312;

	const text = $derived(pick(texts).signature);
	const id = $props.id();

	let address = $state('');
	let message = $state('');
	let signature = $state('');
	let result = $state.raw<{ text: string; good: boolean }>();

	async function verify(): Promise<{ text: string; good: boolean }> {
		const bad = (text: string) => ({ text, good: false });
		const signed = signature.trim().replace(/^0x/, '');
		const length = /^([0-9a-f]{2})*$/i.test(signed) ? signed.length / 2 : 0;
		if (length === SIGNATURE_LENGTH + PUBLIC_KEY_LENGTH) return bad(text.newAccount);
		if (length !== SIGNATURE_LENGTH) return bad(text.length(formatInteger(length)));
		try {
			const { hex } = await app.call('readAddress', address);
			const isBytes = /^0x([0-9a-f]{2})*$/i.test(message);
			const hash = hashMessage(isBytes ? { raw: message as Hex } : message);
			const input = `0x${hex.slice(2).padStart(64, '0')}${hash.slice(2)}${signed}`;
			const { success, output } = await app.call('read', ACCOUNT_SIGNATURE, input);
			// Without the upgrade, there is nothing at this address that could answer
			if (!success || !output) return bad(text.tooEarly);
			const good = BigInt(`0x${output}`) === 1n;
			return { text: good ? text.valid : text.invalid, good };
		} catch (error) {
			return bad(explain((error as Error).message));
		}
	}

	async function check(event: SubmitEvent) {
		event.preventDefault();
		result = undefined;
		result = await verify();
	}
</script>

<p class="muted">{text.about}</p>
<form class="stack" onsubmit={check}>
	<div>
		<label class="label" for="{id}-address">{text.address}</label>
		<input
			id="{id}-address"
			class="field"
			autocomplete="off"
			spellcheck="false"
			placeholder={t().contracts.addressPlaceholder}
			required
			bind:value={address}
		/>
	</div>
	<div>
		<label class="label" for="{id}-message">{text.message}</label>
		<textarea id="{id}-message" class="field" rows="3" bind:value={message}></textarea>
		<p class="small muted">{text.messageNote}</p>
	</div>
	<div>
		<label class="label" for="{id}-signature">{text.signature}</label>
		<textarea
			id="{id}-signature"
			class="field mono"
			rows="4"
			spellcheck="false"
			placeholder="0x…"
			required
			bind:value={signature}
		></textarea>
	</div>
	<button class="button">{text.check}</button>
	<p role="status" class={{ good: result?.good, error: result && !result.good }}>{result?.text}</p>
</form>

<style>
	textarea {
		padding-block: 11px;
		resize: vertical;
	}

	.small {
		margin-top: 6px;
	}

	.good {
		color: var(--accent);
		font-weight: 600;
	}
</style>
