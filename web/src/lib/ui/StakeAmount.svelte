<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import type { Delegation } from '#lib/delegation.svelte.ts';
	import { cleanAmount, formatAmount } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';

	let { delegation }: { delegation: Delegation } = $props();
	const { missing, tooSmall, typed, max } = $derived(delegation);
</script>

<section>
	<label class="label" for="amount">{t().send.amount}</label>
	<div class="amount field">
		<input
			id="amount"
			class="numeric"
			inputmode="decimal"
			autocomplete="off"
			placeholder="0"
			value={typed}
			oninput={(event) => {
				delegation.typed = cleanAmount(event.currentTarget.value);
				event.currentTarget.value = delegation.typed;
			}}
		/>
		<button type="button" onclick={() => delegation.useAll()}>{t().common.all}</button>
	</div>
	<p class={['small', 'numeric', missing || tooSmall ? 'error' : 'muted']} role="status">
		{#if missing}
			{t().stake.atMost(formatAmount(max))}
		{:else if tooSmall && typed !== ''}
			{t().stake.atLeast}
		{:else}
			{t().send.balance(formatAmount(app.status?.available ?? '0'))}
		{/if}
	</p>
</section>

<style>
	.amount {
		display: flex;
		align-items: center;
		gap: 10px;
		padding-right: 6px;
	}

	.amount:focus-within {
		outline: 2px solid var(--text);
		outline-offset: 2px;
	}

	.amount input {
		flex: 1;
		min-width: 0;
		padding: 0;
		border: 0;
		outline: 0;
		background: none;
		font-size: 20px;
		font-weight: 600;
	}

	.amount button {
		min-height: 38px;
		padding: 0 14px;
		border-radius: 9px;
		background: var(--cell);
		font-size: 14px;
		font-weight: 500;
	}
</style>
