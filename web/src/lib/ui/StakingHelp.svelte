<script lang="ts">
	/** How staking works, and what its numbers mean. */
	import { formatAmount, formatInteger, formatYearly, toUnits } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { StakesView } from '#lib/node/types.ts';
	import { totalStake, waitDays, yearlyPercent } from '#lib/stakes.ts';
	import Disclosure from './Disclosure.svelte';
	import Fact from './Fact.svelte';

	let { stakes, title }: { stakes: StakesView | null | undefined; title?: string } = $props();

	const paying = $derived(stakes?.rewardsFrom ? stakes : null);
	/** Round amounts of stake that are far enough from the one of today. */
	const examples = $derived.by(() => {
		if (!paying) return [];
		const digits = ((toUnits(totalStake(paying)) * 2n) / toUnits('1')).toString().length;
		return [`1${'0'.repeat(digits)}`, `1${'0'.repeat(digits + 1)}`];
	});
</script>

<Disclosure label={title ?? t().stake.howTitle}>
	<ul class="stack">
		{#each t().stake.how(waitDays(stakes)) as text (text)}<li>{text}</li>{/each}
	</ul>
</Disclosure>
{#if paying}
	<Disclosure label={t().stake.aprTitle}>
		<ul class="stack">
			{#each t().stake.aprHow as text (text)}<li>{text}</li>{/each}
		</ul>
		<div class="examples">
			<Fact label={t().stake.aprNow(formatAmount(totalStake(paying), 0))}>
				<span class="apr">{formatYearly(yearlyPercent(paying))}</span>
			</Fact>
			{#each examples as total (total)}
				<Fact label={t().stake.aprAt(formatInteger(total))}>
					<span class="apr">{formatYearly(yearlyPercent(paying, undefined, total))}</span>
				</Fact>
			{/each}
		</div>
	</Disclosure>
{/if}

<style>
	.examples {
		max-width: 480px;
		margin-top: 6px;
	}

	ul {
		gap: 8px;
		max-width: 68ch;
	}

	li {
		padding-left: 14px;
		border-left: 2px solid var(--line);
	}
</style>
