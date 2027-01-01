<script lang="ts">
	/** The last look before stake is delegated. */
	import { untrack } from 'svelte';
	import type { Delegation } from '#lib/delegation.svelte.ts';
	import { formatAmount, formatInteger, nameOf } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { waitDays } from '#lib/stakes.ts';
	import AddressText from './AddressText.svelte';
	import Fact from './Fact.svelte';
	import StakeDialog from './StakeDialog.svelte';

	let { delegation, onclose }: { delegation: Delegation; onclose: () => void } = $props();
	// Stays as it is, or every new block would ask for the fee again and empty the password
	const { amount, chosen, daily, parts, stakes } = untrack(() => delegation);
	const request = { delegate: parts };
</script>

<StakeDialog
	title={t().stake.delegateTitle}
	submit={t().stake.confirm}
	{request}
	{onclose}
>
	{#snippet facts()}
		<Fact label={t().send.amount}>{formatAmount(amount ?? '0', 18)} KISI</Fact>
		<Fact label={t().stake.validator}>
			{chosen.length === 1 ? nameOf(chosen[0]) : t().stake.parts(formatInteger(chosen.length))}
		</Fact>
		{#if stakes?.rewardsFrom}
			<Fact label={t().stake.reward}>{t().stake.perDay(formatAmount(daily, 2))}</Fact>
		{/if}
	{/snippet}
	{#if chosen.length === 1}<AddressText address={chosen[0]} />{/if}
	<p class="small muted">{t().stake.risk(waitDays(stakes))}</p>
</StakeDialog>
