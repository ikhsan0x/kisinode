<script lang="ts">
	import { selectorOf, signatureOf, type AbiFunction } from '#lib/abi.ts';
	import * as texts from '../texts/contracts.ts';
	import { pick } from '../texts/index.ts';

	/** Everything that a contract can do. */
	interface Props {
		reads: AbiFunction[];
		writes: AbiFunction[];
		chosen: AbiFunction | undefined;
		onchoose: (item: AbiFunction) => void;
	}

	let { reads, writes, chosen, onchoose }: Props = $props();

	const text = $derived(pick(texts));
	const groups = $derived(
		[
			{ title: text.costsGas, items: writes },
			{ title: text.free, items: reads }
		].filter(({ items }) => items.length > 0)
	);
</script>

{#each groups as { title, items } (title)}
	<div role="group" aria-label={title}>
		<p>{title}</p>
		{#each items as item (signatureOf(item))}
			<button
				type="button"
				title={signatureOf(item)}
				aria-pressed={!!chosen && selectorOf(chosen) === selectorOf(item)}
				onclick={() => onchoose(item)}>{signatureOf(item)}</button
			>
		{/each}
	</div>
{:else}
	<p>{text.noFunctions}</p>
{/each}

<style>
	div + div {
		margin-top: 14px;
	}

	p {
		margin-bottom: 6px;
		color: var(--muted);
		font-size: 13px;
	}

	button {
		display: block;
		width: 100%;
		min-height: 40px;
		padding: 0 12px;
		overflow: hidden;
		border-radius: 9px;
		color: var(--muted);
		font: 400 14px var(--mono);
		text-align: left;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	button:hover {
		color: var(--text);
	}

	[aria-pressed='true'] {
		background: var(--cell);
		color: var(--text);
		font-weight: 600;
	}
</style>
