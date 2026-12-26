<script lang="ts">
	import { explainCall, functionsOf, readAbi, readInput, selectorOf, signatureOf, type Abi } from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import Fact from '#lib/ui/Fact.svelte';
	import Facts from '../Facts.svelte';
	import * as texts from '../texts/developer.ts';
	import { pick } from '../texts/index.ts';

	const text = $derived(pick(texts).callData);
	const id = $props.id();

	let data = $state('');
	let contract = $state('');
	let interfaceText = $state('');
	let failure = $state('');
	let call = $state.raw<Awaited<ReturnType<typeof decode>>>();

	async function decode() {
		const input = data.trim().toLowerCase().replace(/^0x/, '');
		if (!/^([0-9a-f]{2}){4,}$/.test(input)) throw new Error(text.badData);
		if (interfaceText.trim()) {
			const abi = readAbi(interfaceText);
			if (!abi) throw new Error(t().contracts.badAbi);
			return find(abi, input);
		}
		if (!contract.trim()) return explainCall(null, input);
		const { address } = await app.call('readAddress', contract).catch((error: Error) => {
			throw new Error(explain(error.message));
		});
		return explainCall(address, input);
	}

	async function find(abi: Abi, input: string) {
		const item = functionsOf(abi).find((item) => selectorOf(item) === `0x${input.slice(0, 8)}`);
		const args = item && (await readInput(item, input));
		return args ? { item, args, namedBy: undefined } : null;
	}

	async function read(event: SubmitEvent) {
		event.preventDefault();
		failure = '';
		call = undefined;
		try {
			call = await decode();
			if (!call) failure = text.unknown;
		} catch (error) {
			failure = (error as Error).message;
		}
	}
</script>

<form class="stack" onsubmit={read}>
	<div>
		<label class="label" for="{id}-data">{text.data}</label>
		<textarea
			id="{id}-data"
			class="field mono"
			rows="4"
			spellcheck="false"
			placeholder="0xa9059cbb…"
			required
			bind:value={data}
		></textarea>
	</div>
	<div>
		<label class="label" for="{id}-contract">{text.contract}</label>
		<input
			id="{id}-contract"
			class="field"
			autocomplete="off"
			spellcheck="false"
			placeholder={t().contracts.addressPlaceholder}
			bind:value={contract}
		/>
	</div>
	<div>
		<label class="label" for="{id}-abi">{text.abi}</label>
		<textarea
			id="{id}-abi"
			class="field mono"
			rows="2"
			spellcheck="false"
			placeholder="function name(address to, uint256 value)"
			bind:value={interfaceText}
		></textarea>
	</div>
	{#if failure}<p class="error" role="alert">{failure}</p>{/if}
	<button class="button">{text.read}</button>
</form>
{#if call}
	<div class="card" role="status">
		<p class="mono">{signatureOf(call.item)}</p>
		<Facts>
			{#each call.args as { name, text: value }, i (i)}
				<Fact label={name}><span class="mono">{value}</span></Fact>
			{:else}
				<p class="muted">{t().call.noArguments}</p>
			{/each}
		</Facts>
		{#if call.namedBy}<p class="small muted">{t().call[call.namedBy]}</p>{/if}
	</div>
{/if}

<style>
	textarea {
		padding-block: 11px;
		resize: vertical;
	}

	.card p {
		overflow-wrap: anywhere;
	}
</style>
