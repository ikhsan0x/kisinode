<script lang="ts">
	import { encodeCall, isRead, signatureOf, type Abi, type AbiFunction, type Shown } from '#lib/abi.ts';
	import { askContract, readCall } from '#lib/contracts.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import Arguments from './Arguments.svelte';
	import CallValues from './CallValues.svelte';
	import Execute from './Execute.svelte';

	interface Props {
		address: string;
		item: AbiFunction;
		abi: Abi;
		/** Opens the function with these values. */
		filled?: string[];
	}

	let { address, item, abi, filled }: Props = $props();

	const reads = $derived(isRead(item));
	/** Shown at once, since there is nothing to fill in. */
	const simple = $derived(reads && item.inputs.length === 0);

	// Only what it starts with. Afterwards, the user decides
	// svelte-ignore state_referenced_locally
	let texts = $state<string[]>(filled ? item.inputs.map((_, i) => filled[i] ?? '') : []);
	let amount = $state('');
	let failure = $state('');
	let result = $state.raw<Shown>();
	let call = $state.raw<{ input: string; value: string }>();

	const ask = (input: string) => askContract(address, item, input, abi);

	const constant = latest(
		async () => (simple ? ask(encodeCall(item, [])).catch(() => null) : undefined),
		{ timed: false }
	);

	async function run(event: SubmitEvent) {
		event.preventDefault();
		failure = '';
		result = undefined;
		try {
			const typed = await readCall(item, texts, amount);
			if (reads) result = await ask(typed.input);
			else call = typed;
		} catch (error) {
			failure = (error as Error).message;
		}
	}
</script>

{#snippet values(shown: Shown)}
	{#each shown as { name, text }, i (i)}
		<p class="output mono">
			{#if shown.length > 1}<span class="muted">{name}</span>{/if}
			{text}
		</p>
	{/each}
{/snippet}

{#if simple}
	<div class="simple">
		<b>{item.name}</b>
		{#if constant.value}{@render values(constant.value)}{:else if constant.value === null}
			<p class="muted">{t().contracts.unreadable}</p>
		{/if}
	</div>
{:else}
	<details open={!!filled} {@attach (element) => filled && element.scrollIntoView({ block: 'center' })}>
		<summary title={signatureOf(item)}>{item.name}</summary>
		<form class="stack" onsubmit={run}>
			<Arguments params={item.inputs} bind:texts />
			{#if item.stateMutability === 'payable'}
				<div>
					<label class="label" for="value-{item.name}">{t().contracts.value}</label>
					<input
						id="value-{item.name}"
						class="field"
						inputmode="decimal"
						autocomplete="off"
						placeholder="0"
						bind:value={amount}
					/>
				</div>
			{/if}
			{#if failure}<p class="error" role="alert">{failure}</p>{/if}
			{#if result}<div role="status">{@render values(result)}</div>{/if}
			<button class={['button', reads && 'quiet']}>
				{reads ? t().contracts.read : t().contracts.write}
			</button>
		</form>
	</details>
{/if}

{#if call}
	<Execute
		title={item.name}
		submit={t().contracts.write}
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
	.simple {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 2px 12px;
		padding: 11px 0;
	}

	b,
	summary {
		font-weight: 500;
	}

	.simple p {
		margin-left: auto;
	}

	.output {
		overflow-wrap: anywhere;
	}

	summary {
		display: flex;
		align-items: center;
		min-height: 46px;
		cursor: pointer;
	}

	summary::after {
		content: '+';
		margin-left: auto;
		color: var(--muted);
		font-size: 20px;
	}

	details[open] summary::after {
		content: '−';
	}

	form {
		padding-bottom: 14px;
	}
</style>
