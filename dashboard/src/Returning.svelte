<script lang="ts">
	/** Stake that was withdrawn and has to wait before it can be claimed. */
	import { formatAmount } from './format';
	import { settings, span, t } from './texts.svelte';
	import type { State } from './types';

	let { state, onclaim }: { state: State; onclaim: () => void } = $props();

	const ready = $derived(state.unbonding.some(({ ready }) => ready <= state.now));
	const days = $derived(Math.round(state.staking.unbondingSeconds / 86_400));
</script>

<h2>{t().stake.returning}</h2>
{#if state.unbonding.length > 0}
	<ul>
		{#each state.unbonding as part, i (i)}
			<li>
				<span class="numeric">{formatAmount(part.amount, settings.language)} KISI</span>
				<span class="muted">
					{part.ready <= state.now ? t().stake.ready : t().stake.readyAt(span(part.ready - state.now))}
				</span>
			</li>
		{/each}
	</ul>
	<button class="button" disabled={!ready || state.last?.state === 'waiting'} onclick={onclaim}>
		{t().stake.claim}
	</button>
{:else}
	<p class="muted">{t().stake.nothing(days)}</p>
{/if}

<style>
	h2 {
		margin-bottom: 8px;
	}

	li {
		display: flex;
		justify-content: space-between;
		gap: 16px;
		padding: 9px 0;
	}

	.button {
		width: 100%;
		max-width: 420px;
		margin-top: 12px;
	}
</style>
