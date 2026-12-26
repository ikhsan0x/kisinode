<script lang="ts">
	import type { Snippet } from 'svelte';
	import { goto } from '$app/navigation';
	import type { Abi } from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import { tryOut } from '#lib/contracts.ts';
	import { formatAmount, formatCost, fromUnits, toUnits } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Call } from '#lib/node/types.ts';
	import { here } from '#lib/view.ts';
	import Approve from './Approve.svelte';
	import Dialog from './Dialog.svelte';
	import Fact from './Fact.svelte';
	import Group from './Group.svelte';
	import Note from './Note.svelte';

	interface Props {
		title: string;
		/** Text of the button. */
		submit: string;
		/** The contract. Without one, `input` is the code of a new contract. */
		to?: string;
		/** KISI that go along. */
		value?: string;
		input?: string;
		/** Several calls at once, instead of the three above. */
		steps?: Call[];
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
		steps,
		abi,
		returns = false,
		onclose,
		onsent,
		children
	}: Props = $props();

	const calls: Call[] = $derived(steps ?? [{ to, value, input }]);
	const total = $derived(
		fromUnits(calls.reduce((sum, { value = '0' }) => sum + toUnits(value), 0n))
	);

	async function sent(id: string) {
		await onsent?.(id);
		await goto(`${here('/transaction')}?id=${id}`, { replaceState: !returns });
	}
</script>

<Dialog label={title} {onclose}>
	<h2 class="title">{title}</h2>
	{@render children()}
	{#await tryOut(calls, abi)}
		<p class="muted">{t().contracts.trying}</p>
	{:then { fee, session }}
		<Group>
			{#if total !== '0'}
				<Fact label={t().contracts.value}>{formatAmount(total, 18)} KISI</Fact>
			{/if}
			<Fact label={t().send.fee}>{t().send.about(formatCost(session?.fee ?? fee))}</Fact>
		</Group>
		{#if app.status?.peers === 0}<Note>{t().send.offline}</Note>{/if}
		<Approve {calls} {session} {submit} onsent={sent} />
	{:catch error}
		<p class="error" role="alert">{error.message}</p>
	{/await}
</Dialog>

<style>
	h2 {
		font-size: 20px;
	}
</style>
