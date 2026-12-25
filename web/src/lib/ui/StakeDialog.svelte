<script lang="ts">
	import type { Snippet } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import { formatCost } from '#lib/format.ts';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import type { Key, StakeRequest } from '#lib/node/types.ts';
	import Dialog from './Dialog.svelte';
	import Fact from './Fact.svelte';
	import Group from './Group.svelte';
	import Note from './Note.svelte';
	import Unlock from './Unlock.svelte';

	interface Props {
		title: string;
		/** Text of the button. */
		submit: string;
		request: StakeRequest;
		onclose: () => void;
		/** Replaces the page of the transaction. */
		onsent?: () => void;
		/** Rows for the user to check. */
		facts?: Snippet;
		children?: Snippet;
	}

	let { title, submit, request, onclose, onsent, facts, children }: Props = $props();

	/** Fails with a text for the user. */
	async function ask(wanted: StakeRequest): Promise<string> {
		return app.call('quoteStake', wanted).catch((error: Error) => {
			throw new Error(explain(error.message));
		});
	}

	async function send(key: Key) {
		const id = await app.call('stake', key, request);
		if (onsent) onsent();
		else await goto(`${resolve('/app/transaction')}?id=${id}`);
	}
</script>

<Dialog label={title} {onclose}>
	<h2 class="title">{title}</h2>
	{@render children?.()}
	{#await ask(request)}
		<p class="muted">{t().stake.checking}</p>
	{:then fee}
		<Group>
			{@render facts?.()}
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
