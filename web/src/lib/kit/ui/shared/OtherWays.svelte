<script lang="ts">
	/** Agreeing with a signature that somebody else sends, for those without KISI. */
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { tryOut } from '#lib/contracts.ts';
	import { formatDay, nameOf } from '#lib/format.ts';
	import { approveForCall, signApproval, type Proposal, type SharedWallet } from '#lib/kit/shared.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import * as texts from '#lib/kit/texts/shared.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Call, Key } from '#lib/node/types.ts';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Disclosure from '#lib/ui/Disclosure.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Radio from '#lib/ui/Radio.svelte';
	import ShareButtons from '#lib/ui/ShareButtons.svelte';
	import Unlock from '#lib/ui/Unlock.svelte';
	import Section from '../Section.svelte';

	interface Props {
		wallet: SharedWallet;
		proposal: Proposal;
		/** Whether the user may sign. Somebody who has agreed already has no reason to. */
		signs: boolean;
		/** Opens the review of the transaction with the signature of somebody. */
		onsend: (call: Call, owner: string) => void;
	}

	let { wallet, proposal, signs, onsend }: Props = $props();

	const text = $derived(pick(texts).proposal);
	const others = $derived(
		wallet.owners.filter((owner) => owner !== app.address && !proposal.approved.includes(owner))
	);

	let open = $state<'sign' | 'send'>();
	let signature = $state('');
	let problem = $state('');
	let owner = $state('');
	let pasted = $state('');
	const from = $derived(others.includes(owner) ? owner : others[0]);

	async function sign() {
		problem = '';
		// Contracts ask the network for the key, which learns it from the first transaction
		if ((await app.call('account', app.address)).nonce === 0) problem = text.signFirst;
		else open = 'sign';
	}

	async function unlock(key: Key) {
		signature = await signApproval(key, wallet, proposal);
	}

	async function send(event: SubmitEvent) {
		event.preventDefault();
		problem = '';
		if (!/^\s*(0x)?([0-9a-f]{2})+\s*$/i.test(pasted)) {
			problem = text.wrongSignature;
			return;
		}
		const call = await approveForCall(wallet.address, proposal.id, from, pasted);
		try {
			await tryOut([call]);
		} catch {
			problem = text.wrongSignature;
			return;
		}
		onsend(call, from);
		open = undefined;
	}

	function close() {
		open = undefined;
		signature = pasted = problem = '';
	}
</script>

{#if signs || others.length > 0}
	<Section rows>
		<Disclosure label={text.other}>
			<div class="stack">
				{#if signs}
					<p class="muted">{text.signText}</p>
					{#if problem && !open}<p class="error" role="alert">{problem}</p>{/if}
					<button class="button quiet fit" type="button" onclick={sign}><Icon name="key" size={18} />{text.sign}</button>
				{/if}
				{#if others.length > 0}
					<p class="muted">{text.sendText}</p>
					<button class="button quiet fit" type="button" onclick={() => (open = 'send')}>
						<Icon name="up" size={18} />{text.sendSign}
					</button>
				{/if}
			</div>
		</Disclosure>
	</Section>
{/if}

{#if open === 'sign'}
	<Dialog label={text.sign} onclose={close}>
		{#if signature}
			<h2 class="title">{fill(text.signedTitle, proposal.id)}</h2>
			<p>{fill(text.signedText, formatDay(proposal.deadline, app.now))}</p>
			<p class="signature mono" data-testid="signature">{signature}</p>
			<ShareButtons text={signature} />
			<Note>{text.signedBack}</Note>
		{:else}
			<h2 class="title">{text.sign}</h2>
			<p class="muted">{text.signText}</p>
			<Unlock submit={text.sign} working={t().send.working} onunlock={unlock} />
		{/if}
	</Dialog>
{:else if open === 'send'}
	<Dialog label={text.sendSign} onclose={close}>
		<h2 class="title">{text.sendSign}</h2>
		<form class="stack" onsubmit={send}>
			<Radio
				title={text.pasteFrom}
				options={others.map((value) => ({ value, label: nameOf(value) }))}
				value={from}
				onchange={(value) => (owner = value)}
			/>
			<div>
				<label class="label" for="signature">{text.paste}</label>
				<textarea id="signature" class="field mono" rows="3" spellcheck="false" required bind:value={pasted}></textarea>
			</div>
			{#if problem}<p class="error" role="alert">{problem}</p>{/if}
			<button class="button" disabled={!pasted.trim()}>{t().send.review}</button>
		</form>
	</Dialog>
{/if}

<style>
	h2 {
		font-size: 20px;
	}

	.signature {
		max-height: 92px;
		padding: 12px 14px;
		overflow: auto;
		border-radius: 12px;
		background: var(--panel);
		overflow-wrap: anywhere;
	}

	textarea {
		padding-block: 10px;
		resize: vertical;
	}
</style>
