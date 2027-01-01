<script lang="ts">
	import type { Snippet } from 'svelte';
	import { goto } from '$app/navigation';
	import type { Abi } from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import { tryOut } from '#lib/contracts.ts';
	import { formatAmount, formatCost, fromUnits, toUnits } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { changedSince, rememberPaid } from '#lib/nameService.ts';
	import type { Call } from '#lib/node/types.ts';
	import { here } from '#lib/view.ts';
	import AddressText from './AddressText.svelte';
	import Approve from './Approve.svelte';
	import Dialog from './Dialog.svelte';
	import Fact from './Fact.svelte';
	import Group from './Group.svelte';
	import NameCheck from './NameCheck.svelte';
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
		/** The page itself shows what comes next, instead of the one of the transaction. */
		stay?: boolean;
		/** Small, below the button. */
		final?: string;
		/** Who gets something or a right by this, with the names that were typed for them. Says
		 * if a name leads elsewhere than the last time, and looks it up again before signing. */
		people?: { name?: string; address: string }[];
		/** Looks once more right before signing. Gives why nothing may be signed. */
		check?: () => Promise<string | null>;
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
		stay = false,
		final,
		people = [],
		check,
		onclose,
		onsent,
		children
	}: Props = $props();

	const calls: Call[] = $derived(steps ?? [{ to, value, input }]);
	const total = $derived(
		fromUnits(calls.reduce((sum, { value = '0' }) => sum + toUnits(value), 0n))
	);

	/** Who is called. The name of a contract may be one that it gave itself. */
	const targets = $derived([...new Set(calls.flatMap(({ to }) => (to ? [to] : [])))]);

	/** An old state of the chain gives a wrong price, and a number for the transaction that is
	 * used already. Right after the page has loaded, nobody has told this node about newer
	 * blocks yet. Stays true, or the next block would take away what the user is typing. */
	let isReady = $state(false);
	$effect(() => {
		if (app.status?.peers && !app.status.syncing) isReady = true;
	});

	function remaining(fee: string): string {
		const left = toUnits(app.status!.available) - toUnits(total) - toUnits(fee);
		return formatAmount(fromUnits(left > 0n ? left : 0n));
	}

	let namesSeen = $state(false);

	async function checkAll(): Promise<string | null> {
		if (!namesSeen) return t().names.confirmChanged;
		return (await check?.()) ?? changedSince(people);
	}

	async function sent(id: string) {
		rememberPaid(people);
		await onsent?.(id);
		if (!stay) await goto(`${here('/transaction')}?id=${id}`, { replaceState: !returns });
	}
</script>

<Dialog label={title} {onclose}>
	<h2 class="title">{title}</h2>
	{@render children()}
	<NameCheck payments={people} bind:ok={namesSeen} />
	{#if !isReady}
		<p class="muted" role="status">{app.status?.syncing ? t().send.busy : t().contracts.connecting}</p>
	{:else}
		{#await tryOut(calls, abi)}
			<p class="muted">{t().contracts.trying}</p>
		{:then { fee, session }}
			<Group>
				{#each targets as address (address)}
					<Fact label={t().contracts.contract}><AddressText {address} /></Fact>
				{/each}
				{#if total !== '0'}
					<Fact label={t().contracts.value}>{formatAmount(total, 18)} KISI</Fact>
				{/if}
				<Fact label={t().send.fee}>{t().send.about(formatCost(session?.fee ?? fee))}</Fact>
				{#if app.status}
					<Fact label={t().send.remaining}>{remaining(session?.fee ?? fee)} KISI</Fact>
				{/if}
			</Group>
			{#if app.status?.peers === 0}<Note>{t().send.offline}</Note>{/if}
			<Approve {calls} fee={session?.fee ?? fee} {session} {submit} check={checkAll} onsent={sent} />
			{#if final}<p class="small muted final">{final}</p>{/if}
		{:catch error}
			<p class="error" role="alert">{error.message}</p>
		{/await}
	{/if}
</Dialog>

<style>
	h2 {
		font-size: 20px;
	}

	.final {
		text-align: center;
	}
</style>
