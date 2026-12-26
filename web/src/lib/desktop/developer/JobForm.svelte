<script lang="ts">
	/** Makes a scheduled call, and shows what it costs before anything is signed. */
	import { abiFor, functionsOf, isRead, readAbi, selectorOf, type Abi } from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import { readReceiver } from '#lib/contacts.ts';
	import { readCall } from '#lib/contracts.ts';
	import { formatAmount, formatClock, formatCost, formatDay, fromUnits, parseAmount, toUnits } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Receiver } from '#lib/nameService.ts';
	import { SCHEDULER_ABI, highestCost, schedulerCall } from '#lib/services.ts';
	import { KISI_SCHEDULER } from '#lib/system.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import Arguments from '#lib/ui/Arguments.svelte';
	import Execute from '#lib/ui/Execute.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Panel from '../Panel.svelte';
	import * as texts from '../texts/developer.ts';
	import { pick } from '../texts/index.ts';

	const text = $derived(pick(texts).jobs);
	const UNITS = { minutes: 60, hours: 3_600, days: 86_400 };
	const id = $props.id();

	let address = $state('');
	let target = $state.raw<Receiver & { typed: string }>();
	let failure = $state('');
	let interfaceText = $state('');
	let selector = $state('');
	let args = $state<string[]>([]);
	let data = $state('0x');
	let value = $state('');
	let when = $state('');
	let repeat = $state<'never' | keyof typeof UNITS>('never');
	let every = $state(1);
	let runs = $state(0);
	let gas = $state(300_000);
	let deposit = $state('');
	let call = $state.raw<{ input: string; value: string; time: number; cost: bigint }>();

	const receiver = $derived(target?.typed === address ? target : undefined);
	const abi = $derived<Abi | undefined>(
		(receiver && abiFor(receiver.address)) ?? readAbi(interfaceText) ?? undefined
	);
	const writable = $derived(abi ? functionsOf(abi).filter((item) => !isRead(item)) : []);
	const item = $derived(writable.find((item) => selectorOf(item) === selector));
	const baseFee = $derived(app.status?.baseFee);
	const dataBytes = $derived(item ? 4 + 32 * item.inputs.length : Math.max(0, data.length - 2) / 2);
	const cost = $derived(baseFee ? highestCost(gas, dataBytes, baseFee) : undefined);

	async function read() {
		failure = '';
		if (!address.trim()) return;
		try {
			const found = await readReceiver(address);
			target = { ...found, typed: address };
		} catch (error) {
			failure = (error as Error).message;
		}
	}

	async function review(event: SubmitEvent) {
		event.preventDefault();
		await read();
		if (!receiver) return;
		try {
			let input = data.trim() || '0x';
			if (item) ({ input } = await readCall(item, args, '0'));
			if (!/^0x([0-9a-f]{2})*$/i.test(input)) throw new Error(t().contracts.badValue);
			const amount = parseAmount(value || '0');
			const paid = parseAmount(deposit);
			if (amount === null || paid === null) throw new Error(t().errors.bad_amount);
			const time = Math.floor(new Date(when).getTime() / 1000);
			if (!(time > app.now)) throw new Error(text.soonest);
			const needed = toUnits(amount) + (cost ?? 0n);
			if (toUnits(paid) < needed) throw new Error(text.short(formatCost(fromUnits(needed))));
			const interval = repeat === 'never' ? 0 : every * UNITS[repeat];
			const encoded = schedulerCall('schedule', [
				receiver.hex,
				input,
				toUnits(amount),
				gas,
				BigInt(time),
				interval,
				interval ? runs : 0
			]);
			call = { input: encoded, value: paid, time, cost: needed };
		} catch (error) {
			failure = (error as Error).message;
		}
	}
</script>

<Panel title={text.new}>
	<form class="stack" onsubmit={review}>
		<div>
			<label class="label" for="{id}-target">{text.address}</label>
			<input
				id="{id}-target"
				class="field"
				required
				autocomplete="off"
				autocapitalize="off"
				spellcheck="false"
				bind:value={address}
				onchange={read}
			/>
			{#if receiver}<div class="target"><AddressText address={receiver.address} /></div>{/if}
		</div>
		{#if !(receiver && abiFor(receiver.address))}
			<div>
				<label class="label" for="{id}-abi">{text.abi}</label>
				<textarea id="{id}-abi" class="field mono" rows="2" spellcheck="false" bind:value={interfaceText}></textarea>
				<p class="small muted">{text.abiHint}</p>
			</div>
		{/if}
		{#if writable.length}
			<div>
				<label class="label" for="{id}-function">{text.function}</label>
				<select id="{id}-function" class="field" bind:value={selector} onchange={() => (args = [])}>
					<option value="">{text.none_}</option>
					{#each writable as item (selectorOf(item))}
						<option value={selectorOf(item)}>{item.name}</option>
					{/each}
				</select>
			</div>
		{/if}
		{#if item}
			<Arguments params={item.inputs} bind:texts={args} />
		{:else}
			<div>
				<label class="label" for="{id}-data">{text.data}</label>
				<input id="{id}-data" class="field mono" spellcheck="false" autocomplete="off" bind:value={data} />
			</div>
		{/if}
		<div class="pair">
			<div>
				<label class="label" for="{id}-when">{text.when}</label>
				<input id="{id}-when" class="field" type="datetime-local" required bind:value={when} />
			</div>
			<div>
				<label class="label" for="{id}-repeat">{text.repeat}</label>
				<select id="{id}-repeat" class="field" bind:value={repeat}>
					<option value="never">{text.never}</option>
					<option value="minutes">{text.every(text.minutes)}</option>
					<option value="hours">{text.every(text.hours)}</option>
					<option value="days">{text.every(text.days)}</option>
				</select>
			</div>
		</div>
		{#if repeat !== 'never'}
			<div class="pair">
				<div>
					<label class="label" for="{id}-every">{text.how}</label>
					<input id="{id}-every" class="field" type="number" min="1" bind:value={every} />
				</div>
				<div>
					<label class="label" for="{id}-runs">{text.runs}</label>
					<input id="{id}-runs" class="field" type="number" min="0" bind:value={runs} />
				</div>
			</div>
		{/if}
		<div class="pair">
			<div>
				<label class="label" for="{id}-value">{text.value}</label>
				<input id="{id}-value" class="field" inputmode="decimal" autocomplete="off" placeholder="0" bind:value />
			</div>
			<div>
				<label class="label" for="{id}-gas">{text.gas}</label>
				<input id="{id}-gas" class="field" type="number" min="20000" max="2500000" required aria-describedby="{id}-slot" bind:value={gas} />
			</div>
		</div>
		<p id="{id}-slot" class="small muted">{pick(texts).newSlot}</p>
		<div>
			<label class="label" for="{id}-deposit">{text.deposit} (KISI)</label>
			<input id="{id}-deposit" class="field" inputmode="decimal" autocomplete="off" required bind:value={deposit} />
			{#if cost !== undefined}
				<p class="small muted">{text.costNow(formatCost(fromUnits(cost)))}</p>
			{/if}
		</div>
		{#if failure}<p class="error" role="alert">{failure}</p>{/if}
		<button class="button">{text.review}</button>
	</form>
</Panel>

{#if call && receiver}
	<Execute
		title={text.reviewTitle}
		submit={t().send.confirm}
		to={KISI_SCHEDULER}
		value={call.value}
		input={call.input}
		abi={SCHEDULER_ABI}
		returns
		onclose={() => (call = undefined)}
	>
		<Group>
			<div class="who">
				<span class="muted">{text.target}</span>
				<AddressText address={receiver.address} />
			</div>
			<Fact label={text.next}>{formatDay(call.time, app.now)} {formatClock(call.time)}</Fact>
			<Fact label={text.deposit}>{formatAmount(call.value, 18)} KISI</Fact>
			<Fact label={text.cost}>{formatCost(fromUnits(call.cost))} KISI</Fact>
		</Group>
	</Execute>
{/if}

<style>
	.pair {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 12px;
	}

	.field {
		width: 100%;
	}

	.target {
		margin-top: 6px;
	}

	.who {
		display: flex;
		flex-direction: column;
		gap: 4px;
		padding: 10px 0;
	}
</style>
