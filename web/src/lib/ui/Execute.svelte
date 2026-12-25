<script lang="ts">
	import type { Snippet } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { explainRefusal, type Abi } from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, formatCost } from '#lib/format.ts';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import type { Key } from '#lib/node/types.ts';
	import Dialog from './Dialog.svelte';
	import Fact from './Fact.svelte';
	import Group from './Group.svelte';
	import Note from './Note.svelte';
	import Unlock from './Unlock.svelte';

	interface Props {
		title: string;
		/** Text of the button. */
		submit: string;
		/** The contract. Without one, `input` is the code of a new contract. */
		to?: string;
		/** KISI that go along. */
		value?: string;
		input: string;
		/** Tells what the errors of the contract mean. */
		abi?: Abi;
		/** Whether the way back leads to this page, because people do more here. */
		returns?: boolean;
		onclose: () => void;
		/** Runs after the transaction was sent, and before its page opens. */
		onsent?: (id: string) => Promise<void>;
		/** What the user should check. */
		children: Snippet;
	}

	let {
		title,
		submit,
		to,
		value = '0',
		input,
		abi,
		returns = false,
		onclose,
		onsent,
		children
	}: Props = $props();

	/** Fails with a text for the user. */
	async function ask(): Promise<string> {
		const quote = await app.call('quote', to, value, input).catch((error: Error) => {
			throw new Error(explain(error.message));
		});
		if (!quote.answer.success) throw new Error(await explainRefusal(quote.answer, abi));
		return quote.fee;
	}

	async function send(key: Key) {
		const id = await app.call('send', key, to, value, input);
		await onsent?.(id);
		await goto(`${resolve('/app/transaction')}?id=${id}`, { replaceState: !returns });
	}
</script>

<Dialog label={title} {onclose}>
	<h2 class="title">{title}</h2>
	{@render children()}
	{#await ask()}
		<p class="muted">{t().contracts.trying}</p>
	{:then fee}
		<Group>
			{#if value !== '0'}
				<Fact label={t().contracts.value}>{formatAmount(value, 18)} KISI</Fact>
			{/if}
			<Fact label={t().send.fee}>{t().send.about(formatCost(fee))}</Fact>
		</Group>
		{#if app.status?.peers === 0}<Note>{t().send.offline}</Note>{/if}
		<Unlock {submit} working={t().send.working} onunlock={send} />
	{:catch error}
		<p class="error" role="alert">{error.message}</p>
	{/await}
</Dialog>

<style>
	h2 {
		font-size: 20px;
	}
</style>
