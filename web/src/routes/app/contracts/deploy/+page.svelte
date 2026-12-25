<script lang="ts">
	import { resolve } from '$app/paths';
	import {
		BadValue,
		constructorOf,
		encodeCreate,
		parseValues,
		readAbi,
		readCompiled
	} from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import { createdBy } from '#lib/contracts.ts';
	import { formatInteger, parseAmount } from '#lib/format.ts';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import Arguments from '#lib/ui/Arguments.svelte';
	import ContractsSoon from '#lib/ui/ContractsSoon.svelte';
	import Execute from '#lib/ui/Execute.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Page from '#lib/ui/Page.svelte';

	let code = $state('');
	let interfaceText = $state('');
	let name = $state('');
	let texts = $state<string[]>([]);
	let amount = $state('');
	let failure = $state('');
	let call = $state.raw<{ input: string; value: string }>();

	const compiled = $derived(readCompiled(code));
	/** Of the file, or typed separately. */
	const abi = $derived(compiled?.abi ?? (interfaceText.trim() ? readAbi(interfaceText) : undefined));
	const builder = $derived(constructorOf(abi ?? undefined));
	const inputs = $derived(builder?.inputs ?? []);

	async function load(event: Event & { currentTarget: HTMLInputElement }) {
		const file = event.currentTarget.files?.[0];
		if (!file) return;
		code = await file.text();
		name ||= file.name.replace(/\.[^.]*$/, '');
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
			const { message } = error as Error;
			failure =
				error instanceof BadValue || !/^[a-z_]+$/.test(message)
					? t().contracts.badValue
					: explain(message);
		}
	}
</script>

<Page title={t().contracts.deploy} back={resolve('/app/contracts')}>
	<ContractsSoon />
	<form class="stack" onsubmit={review}>
		<div>
			<label class="label" for="file">{t().contracts.file}</label>
			<input id="file" class="field file" type="file" accept=".json,.bin,.hex,.txt" onchange={load} />
			<p class="small muted">{t().contracts.fileNote}</p>
		</div>
		<div>
			<label class="label" for="code">{t().contracts.code}</label>
			<textarea id="code" class="field mono" rows="4" spellcheck="false" bind:value={code}></textarea>
		</div>
		{#if compiled && !compiled.abi}
			<div>
				<label class="label" for="abi">{t().contracts.abi}</label>
				<textarea
					id="abi"
					class="field mono"
					rows="3"
					spellcheck="false"
					bind:value={interfaceText}
				></textarea>
				<p class="small muted">{t().contracts.abiNote}</p>
			</div>
		{/if}
		<div>
			<label class="label" for="name">{t().contracts.name}</label>
			<input id="name" class="field" autocomplete="off" maxlength="40" bind:value={name} />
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
		<button class="button" disabled={!code.trim() || !app.status?.contracts}>
			{t().send.review}
		</button>
	</form>
</Page>

{#if call}
	<Execute
		title={t().contracts.deploy}
		submit={t().contracts.create}
		value={call.value}
		input={call.input}
		abi={abi ?? undefined}
		onclose={() => (call = undefined)}
		onsent={(id) => createdBy(id, name.trim() || t().contracts.unnamed, abi ?? [])}
	>
		<Group>
			<Fact label={t().contracts.name}>{name.trim() || t().contracts.unnamed}</Fact>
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
</style>
