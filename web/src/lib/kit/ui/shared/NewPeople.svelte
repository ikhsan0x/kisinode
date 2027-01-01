<script lang="ts">
	/** Who joins, leaves and stays. Whole addresses of everybody, to compare. */
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as texts from '#lib/kit/texts/shared.ts';
	import Tag from '../Tag.svelte';
	import Payee from './Payee.svelte';
	import type { Member } from './PeopleRule.svelte';

	let { before, after, names = [] }: { before: string[]; after: string[]; names?: Member[] } = $props();

	const text = $derived(pick(texts).people);
	const all = $derived([
		...after.map((address) =>
			before.includes(address)
				? { address, label: text.stays }
				: { address, label: text.joins, kind: 'good' as const }
		),
		...before
			.filter((address) => !after.includes(address))
			.map((address) => ({ address, label: text.leaves, kind: 'bad' as const }))
	]);
</script>

{#each all as { address, label, kind } (address)}
	{#snippet end()}<Tag text={label} {kind} />{/snippet}
	<Payee {address} name={names.find((one) => one.address === address)?.name} {end} />
{/each}
