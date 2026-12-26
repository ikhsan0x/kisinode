<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { fromUnits, parseAmount, toUnits } from '#lib/format.ts';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import * as texts from '../texts/developer.ts';
	import { pick } from '../texts/index.ts';

	const text = $derived(pick(texts).convert);
	const id = $props.id();

	/** How many decimals each of them has. */
	const DECIMALS = { KISI: 18, Gwei: 9, units: 0 };
	type Unit = keyof typeof DECIMALS;

	let amounts = $state<Record<Unit, string>>({ KISI: '1', Gwei: '1000000000', units: '1000000000000000000' });
	let address = $state(app.address);

	/** In the smallest unit. `null` if it is not complete, or smaller than that. */
	function read(typed: string, unit: Unit): bigint | null {
		if (/^0x[0-9a-f]+$/i.test(typed)) return BigInt(typed);
		const amount = parseAmount(typed);
		const digits = amount?.split('.')[1]?.length ?? 0;
		return amount === null || digits > DECIMALS[unit] ? null : toUnits(amount, DECIMALS[unit]);
	}

	function change(typed: string, unit: Unit) {
		const { decimal } = settings.stored;
		// Only the smallest unit is ever written in hexadecimal, as in answers of the RPC
		const isHex = unit === 'units' && /^0x/i.test(typed);
		const value = isHex ? typed : typed.replace(/[^\d.,]/g, '').replace(/[.,]/g, decimal);
		amounts[unit] = value;
		const units = read(value, unit);
		for (const other of Object.keys(DECIMALS) as Unit[]) {
			if (other === unit) continue;
			const plain = units === null ? '' : fromUnits(units, DECIMALS[other]);
			amounts[other] = plain.replace('.', decimal);
		}
		return value;
	}
</script>

<div class="stack">
	{#each Object.keys(DECIMALS) as Unit[] as unit (unit)}
		<div>
			<label class="label" for="{id}-{unit}">{unit === 'units' ? text.units : unit}</label>
			<input
				id="{id}-{unit}"
				class="field mono"
				autocomplete="off"
				spellcheck="false"
				value={amounts[unit]}
				oninput={(event) => (event.currentTarget.value = change(event.currentTarget.value, unit))}
			/>
		</div>
	{/each}
	<p class="small muted">{text.unitsNote}</p>
	<div>
		<label class="label" for="{id}-address">{text.address}</label>
		<input
			id="{id}-address"
			class="field mono"
			autocomplete="off"
			spellcheck="false"
			bind:value={address}
		/>
	</div>
	{#if address.trim()}
		{#await app.call('readAddress', address) then both}
			{#each [[text.native, both.address], [t().address.hex, both.hex]] as [name, value] (name)}
				<div>
					<span class="small muted">{name}</span><br />
					<CopyButton text={value} label={value} />
				</div>
			{/each}
		{:catch error}
			<p class="error">{explain(error.message)}</p>
		{/await}
	{/if}
</div>
