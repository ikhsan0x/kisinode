<script lang="ts">
	import { formatInteger } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionDetails } from '#lib/node/types.ts';

	/** What the gas was for. The size matters most, because of the signature. */
	let { details }: { details: TransactionDetails } = $props();

	const parts = $derived([
		{ name: 'start', gas: details.gasStart, label: t().transaction.gasStart },
		{
			name: 'size',
			gas: details.gasSize,
			label: t().transaction.gasSize(formatInteger(details.bytes))
		},
		{
			name: 'contract',
			gas: details.gasUsed - details.gasStart - details.gasSize,
			label: t().transaction.gasContract
		}
	]);
</script>

<div data-testid="gas">
	<span class="bar" aria-hidden="true">
		{#each parts as { name, gas } (name)}
			{#if gas > 0}<span class={name} style:flex-grow={gas}></span>{/if}
		{/each}
	</span>
	<ul class="small numeric">
		{#each parts as { name, gas, label } (name)}
			{#if gas > 0}
				<li><span class={['mark', name]}></span><span class="muted">{label}</span> {formatInteger(gas)}</li>
			{/if}
		{/each}
	</ul>
</div>

<style>
	div {
		padding: 11px 0;
	}

	.bar {
		display: flex;
		gap: 2px;
		height: 8px;
		overflow: hidden;
		border-radius: 4px;
	}

	.bar > span {
		flex: 0 0 2px;
	}

	ul {
		display: flex;
		flex-wrap: wrap;
		gap: 3px 16px;
		margin-top: 7px;
	}

	li {
		display: flex;
		align-items: center;
		gap: 6px;
	}

	.mark {
		width: 8px;
		height: 8px;
		border-radius: 2px;
	}

	.start {
		background: var(--edge);
	}

	.size {
		background: var(--mine);
	}

	.contract {
		background: var(--block);
	}
</style>
