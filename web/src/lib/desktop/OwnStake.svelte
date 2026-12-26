<script lang="ts">
	/** What the user has delegated, and what is on its way back. */
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, formatDuration, formatYearly, nameOf } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import type { StakesView } from '#lib/node/types.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { claimable, waitDays, yearlyPercent } from '#lib/stakes.ts';
	import AddressLink from '#lib/ui/AddressLink.svelte';
	import ClaimStake from '#lib/ui/ClaimStake.svelte';
	import WithdrawStake from '#lib/ui/WithdrawStake.svelte';
	import { here } from '#lib/view.ts';
	import Panel from './Panel.svelte';
	import ValidatorState from './ValidatorState.svelte';
	import { pick } from './texts/index.ts';
	import * as texts from './texts/staking.ts';

	let { stakes }: { stakes: StakesView | null | undefined } = $props();

	const text = $derived(pick(texts));
	const own = $derived(stakes?.own);
	const working = latest(() => app.call('validators'));
	const paying = $derived(stakes?.rewardsFrom ? stakes : null);
	const claim = $derived(claimable(stakes));
	const shown = (amount: string) =>
		settings.stored.hideBalance ? '••••••' : formatAmount(amount);

	let withdrawing = $state.raw<[validator: string, amount: string]>();
	let claiming = $state(false);
</script>

{#snippet aside()}
	{#if app.status?.staking && !app.status.syncing}
		<a class="button fit small" href={here('/stake/delegate')}>{t().stake.delegate}</a>
	{/if}
{/snippet}

<Panel title={t().stake.mine} {aside}>
	{#if own?.delegations.length}
		<div class="scroller">
			<table class="table">
				<thead>
					<tr>
						<th scope="col">{t().stake.validator}</th>
						<th scope="col" class="right">{text.yours}</th>
						<th scope="col" class="right">{t().stake.apr}</th>
						<th scope="col">{text.state}</th>
						<th scope="col"></th>
					</tr>
				</thead>
				<tbody>
					{#each own.delegations as [validator, amount] (validator)}
						{const stake = $derived(stakes?.validators.find(({ address }) => address === validator))}
						{const work = $derived(working.value?.find(({ address }) => address === validator))}
						<tr>
							<th scope="row"><AddressLink address={validator} /></th>
							<td class="right">{shown(amount)}</td>
							<td class="right apr">
								{paying && stake ? formatYearly(yearlyPercent(paying, stake)) : '–'}
							</td>
							<td><ValidatorState {stake} {work} /></td>
							<td class="right">
								<button
									class="button quiet fit small"
									type="button"
									aria-label={t().stake.withdrawFrom(nameOf(validator))}
									onclick={() => (withdrawing = [validator, amount])}>{t().stake.withdraw}</button
								>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{:else if stakes !== undefined}
		<p class="muted">{text.nothing}</p>
	{/if}
	{#if own?.unbonding.length}
		<div class="scroller back">
			<table class="table">
				<thead>
					<tr>
						<th scope="col">{t().stake.unbonding}</th>
						<th scope="col">{text.ready}</th>
						<th scope="col"></th>
					</tr>
				</thead>
				<tbody>
					{#each own.unbonding as { amount, ready }, i (i)}
						<tr>
							<th scope="row">{shown(amount)} KISI</th>
							<td>
								{ready === null
									? t().stake.ready
									: t().stake.readyIn(formatDuration(Math.max(60, ready - app.now)))}
							</td>
							<td class="right">
								<button
									class="button quiet fit small"
									type="button"
									disabled={ready !== null}
									onclick={() => (claiming = true)}>{text.claim}</button
								>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{/if}
</Panel>

{#if withdrawing}
	{const [validator, amount] = $derived(withdrawing)}
	<WithdrawStake
		{validator}
		{amount}
		waitDays={waitDays(stakes)}
		onclose={() => (withdrawing = undefined)}
	/>
{/if}

{#if claiming && claim !== null}
	<ClaimStake amount={claim} onclose={() => (claiming = false)} />
{/if}

<style>
	.back {
		margin-top: 18px;
	}

	th :global(a) {
		color: var(--text);
	}

	.button {
		text-decoration: none;
	}
</style>
