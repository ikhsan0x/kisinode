<script lang="ts">
	import { encodeCreate, parseValues } from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import { createdBy, explainValue } from '#lib/contracts.ts';
	import { Draft } from '#lib/draft.svelte.ts';
	import { formatInteger, parseAmount } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import Arguments from './Arguments.svelte';
	import Execute from './Execute.svelte';
	import Fact from './Fact.svelte';
	import Group from './Group.svelte';

	/** The draft belongs to whoever shows more about it. */
	let { draft = new Draft() }: { draft?: Draft } = $props();

	let texts = $state<string[]>([]);
	let amount = $state('');
	let failure = $state('');
	let call = $state.raw<{ input: string; value: string }>();

	const { compiled, abi, builder, inputs } = $derived(draft);
	const name = $derived(draft.name.trim() || t().contracts.unnamed);

	async function load(event: Event & { currentTarget: HTMLInputElement }) {
		const file = event.currentTarget.files?.[0];
		if (!file) return;
		draft.code = await file.text();
		draft.name ||= file.name.replace(/\.[^.]*$/, '');
	}

	async function review(event: SubmitEvent) {
		event.preventDefault();
		failure = '';
		const value = parseAmount(amount || '0');
		if (!compiled) failure = t().contracts.badCode;
		else if (abi === null) failure = t().contracts.badAbi;
		else if (value === null) failure = t().errors.bad_amount;
		if (failure || !compiled || value === null) return;
		try {
			const args = await parseValues(inputs, texts);
			const { bytecode } = compiled;
			call = { input: encodeCreate({ abi: abi ?? undefined, bytecode }, args), value };
		} catch (error) {
			failure = explainValue(error);
		}
	}
</script>

<form class="stack" onsubmit={review}>
	<div>
		<label class="label" for="file">{t().contracts.file}</label>
		<input id="file" class="field file" type="file" accept=".json,.bin,.hex,.txt" onchange={load} />
		<p class="small muted">{t().contracts.fileNote}</p>
	</div>
	<div>
		<label class="label" for="code">{t().contracts.code}</label>
		<textarea id="code" class="field mono" rows="4" spellcheck="false" bind:value={draft.code}></textarea>
	</div>
	{#if compiled && !compiled.abi}
		<div>
			<label class="label" for="abi">{t().contracts.abi}</label>
			<textarea
				id="abi"
				class="field mono"
				rows="3"
				spellcheck="false"
				bind:value={draft.interfaceText}
			></textarea>
			<p class="small muted">{t().contracts.abiNote}</p>
		</div>
	{/if}
	<div>
		<label class="label" for="name">{t().contracts.name}</label>
		<input id="name" class="field" autocomplete="off" maxlength="40" bind:value={draft.name} />
	</div>
	<Arguments params={inputs} bind:texts />
	{#if builder?.stateMutability === 'payable'}
		<div>
			<label class="label" for="value">{t().contracts.value}</label>
			<input
				id="value"
				class="field"
				inputmode="decimal"
				autocomplete="off"
				placeholder="0"
				bind:value={amount}
			/>
		</div>
	{/if}
	{#if failure}<p class="error" role="alert">{failure}</p>{/if}
	<button class="button" disabled={!draft.code.trim() || !app.status?.contracts}>
		{t().send.review}
	</button>
</form>

{#if call}
	<Execute
		title={t().contracts.deploy}
		submit={t().contracts.create}
		value={call.value}
		input={call.input}
		abi={abi ?? undefined}
		onclose={() => (call = undefined)}
		onsent={(id) => createdBy(id, name, abi ?? [])}
	>
		<Group>
			<Fact label={t().contracts.name}>{name}</Fact>
			<Fact label={t().block.size}>
				{t().transaction.bytes(formatInteger(call.input.length / 2 - 1))}
			</Fact>
		</Group>
	</Execute>
{/if}

<style>
	textarea,
	.file {
		padding-block: 11px;
	}

	.file::file-selector-button {
		margin-right: 12px;
		padding: 2px 10px;
		border: 0;
		border-radius: 7px;
		background: var(--cell);
		color: var(--text);
		font: inherit;
		font-size: 14px;
	}

	textarea {
		resize: vertical;
		font-size: 16px;
	}

	.small {
		margin-top: 6px;
	}

	/* On a computer, a button is as wide as its text */
	:global(.desktop) .button {
		align-self: flex-start;
		width: auto;
	}
</style>
