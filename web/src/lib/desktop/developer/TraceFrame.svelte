<script lang="ts">
	import { formatAmount, formatInteger } from '#lib/format.ts';
	import AddressLink from '#lib/ui/AddressLink.svelte';
	import * as texts from '../texts/developer.ts';
	import { pick } from '../texts/index.ts';
	import type { Frame } from './trace.ts';
	import TraceFrame from './TraceFrame.svelte';

	let { frame }: { frame: Frame } = $props();
	const text = $derived(pick(texts).trace);
</script>

<li>
	<div class="line">
		<span class="tag">{frame.kind}</span>
		<span>
			<AddressLink address={frame.from} />
			<span class="muted">→</span>
			{#if frame.to}<AddressLink address={frame.to} />{/if}
		</span>
		{#if frame.action}<span class="mono">{frame.action}</span>{/if}
		{#if frame.value !== '0'}<b>{formatAmount(frame.value, 18)} KISI</b>{/if}
		<span class="muted gas">{text.gas(formatInteger(frame.gas))}</span>
	</div>
	{#if frame.error}<p class="error small">{frame.error}</p>{/if}
	{#if frame.calls.length > 0}
		<ul>
			{#each frame.calls as call, i (i)}<TraceFrame frame={call} />{/each}
		</ul>
	{/if}
	{#if frame.left > 0}<p class="small muted">{text.left(formatInteger(frame.left))}</p>{/if}
</li>

<style>
	.line {
		display: flex;
		align-items: baseline;
		gap: 12px;
		padding: 7px 0;
		white-space: nowrap;
	}

	.gas {
		margin-left: auto;
		font-variant-numeric: tabular-nums;
	}

	b {
		font-weight: 600;
	}

	/* Everything that a call has caused is further to the right */
	ul {
		margin-left: 10px;
		padding-left: 16px;
		border-left: 1px solid var(--line);
	}
</style>
