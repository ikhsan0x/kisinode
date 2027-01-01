<script lang="ts">
	import { isRead, readInput, selectorOf, type Abi, type AbiFunction, type Shown } from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import { askContract, readCall, tryOut } from '#lib/contracts.ts';
	import { formatCost, formatInteger } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Quote } from '#lib/node/types.ts';
	import Arguments from '#lib/ui/Arguments.svelte';
	import CallValues from '#lib/ui/CallValues.svelte';
	import Execute from '#lib/ui/Execute.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Facts from '../Facts.svelte';
	import * as texts from '../texts/contracts.ts';
	import { pick } from '../texts/index.ts';
	import { batch } from './batch.svelte.ts';

	/** The fields of one function, and what it would do with these values. */
	interface Props {
		address: string;
		item: AbiFunction;
		abi: Abi;
		filled: string[];
	}

	let { address, item, abi, filled }: Props = $props();

	/** So that not every letter runs the contract. */
	const PAUSE_MS = 250;

	const text = $derived(pick(texts));
	const id = $props.id();
	const reads = $derived(isRead(item));

	// Only what it starts with. Afterwards, the user decides
	// svelte-ignore state_referenced_locally
	let typed = $state<string[]>(item.inputs.map((_, i) => filled[i] ?? ''));
	let amount = $state('');
	let failure = $state('');
	let call = $state.raw<{ input: string; value: string }>();
	let tried = $state.raw<{ shown: Shown } | { quote: Quote } | { failure: string }>();

	const complete = $derived(item.inputs.every(({ type }, i) => type === 'string' || typed[i]?.trim()));
	const height = $derived(app.status?.height);

	async function attempt(values: string[], amount: string) {
		try {
			const { input, value } = await readCall(item, values, amount);
			if (reads) return { shown: await askContract(address, item, input, abi) };
			return { quote: await tryOut([{ to: address, value, input }], abi) };
		} catch (error) {
			return { failure: (error as Error).message };
		}
	}

	$effect(() => {
		void height;
		const values = [...typed];
		const along = amount;
		if (!complete) {
			tried = undefined;
			return;
		}
		let outdated = false;
		const timer = setTimeout(async () => {
			const next = await attempt(values, along);
			if (!outdated) tried = next;
		}, PAUSE_MS);
		return () => {
			outdated = true;
			clearTimeout(timer);
		};
	});

	/** Gives the call to `use`, if everything can be read. */
	async function read(use: (call: { input: string; value: string }) => void | Promise<void>) {
		failure = '';
		try {
			await use(await readCall(item, typed, amount));
		} catch (error) {
			failure = (error as Error).message;
		}
	}

	const send = (event: SubmitEvent) => {
		event.preventDefault();
		if (!reads) void read((ready) => void (call = ready));
	};
	const collect = () =>
		read(async ({ input, value }) => {
			const values = (await readInput(item, input.replace(/^0x/, ''))) ?? [];
			const texts = values.map(({ text }) => text);
			batch.add({ item, abi, texts, call: { to: address, value, input } });
		});
</script>

<div class="head">
	<h2>{item.name}</h2>
	<span class="mono muted">{selectorOf(item)}</span>
</div>
<form onsubmit={send}>
	<Arguments params={item.inputs} bind:texts={typed} />
	{#if item.stateMutability === 'payable'}
		<div>
			<label class="label" for={id}>{t().contracts.value}</label>
			<input {id} class="field" inputmode="decimal" autocomplete="off" placeholder="0" bind:value={amount} />
		</div>
	{/if}
	<section aria-label={text.tried} aria-live="polite">
		<h3>{text.tried}</h3>
		{#if !complete}
			<p class="muted">{text.fillIn}</p>
		{:else if !tried}
			<p class="muted">{text.trying}</p>
		{:else if 'failure' in tried}
			<p class="error">{tried.failure}</p>
		{:else if 'shown' in tried}
			<Facts>
				{#each tried.shown as { name, type, text: value }, i (i)}
					<Fact label={name === type ? text.result : name}><span class="mono">{value}</span></Fact>
				{/each}
			</Facts>
			<p class="muted small">{text.refreshed}</p>
		{:else}
			<Facts>
				<Fact label={text.result}>{text.succeeds}</Fact>
				{#if tried.quote.gasLimit !== null}
					<Fact label={text.gas}>{formatInteger(tried.quote.gasLimit)}</Fact>
				{/if}
				<Fact label={text.fee}>{t().send.about(formatCost(tried.quote.session?.fee ?? tried.quote.fee))}</Fact>
			</Facts>
		{/if}
	</section>
	{#if failure}<p class="error" role="alert">{failure}</p>{/if}
	{#if !reads}
		<div class="buttons">
			<button class="button fit">{text.send}</button>
			{#if app.status?.sessions}
				<button
					class="button quiet fit"
					type="button"
					disabled={!complete || batch.isFull}
					onclick={collect}
				>
					<Icon name="plus" size={18} />{text.addToBatch}
				</button>
			{/if}
		</div>
	{/if}
</form>

{#if call}
	<Execute
		title={item.name}
		submit={text.send}
		to={address}
		value={call.value}
		input={call.input}
		{abi}
		returns
		onclose={() => (call = undefined)}
	>
		<CallValues {item} input={call.input} />
	</Execute>
{/if}

<style>
	.head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		min-height: 24px;
		margin-bottom: 12px;
	}

	h2 {
		overflow-wrap: anywhere;
		font-size: 16px;
		font-weight: 600;
	}

	form {
		display: flex;
		flex-direction: column;
		gap: 14px;
	}

	section {
		padding: 14px 16px;
		border: 1px solid var(--line);
		border-radius: 10px;
		background: var(--ground);
		font-size: 14px;
	}

	h3 {
		margin: 0 0 6px;
		font-size: 13.5px;
		font-weight: 600;
	}

	.small {
		margin-top: 6px;
	}

	.buttons {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
	}
</style>
