<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import {
		formatAmount,
		formatDuration,
		formatInteger,
		formatYearly,
		nameOf
	} from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import {
		active,
		claimable,
		dailyReward,
		totalStake,
		waitDays,
		yearlyPercent
	} from '#lib/stakes.ts';
	import { here } from '#lib/view.ts';
	import ClaimStake from '#lib/ui/ClaimStake.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
	import StakingHelp from '#lib/ui/StakingHelp.svelte';
	import StakingSoon from '#lib/ui/StakingSoon.svelte';
	import Tiles from '#lib/ui/Tiles.svelte';
	import WithdrawStake from '#lib/ui/WithdrawStake.svelte';

	const stakes = latest(() => app.call('stakes'), { timed: false });
	const own = $derived(stakes.value?.own);
	const hidden = $derived(settings.stored.hideBalance);
	const daily = $derived(
		stakes.value?.rewardsFrom ? dailyReward(stakes.value, stakes.value.own.delegations) : null
	);
	const paying = $derived(stakes.value?.rewardsFrom ? stakes.value : null);
	const byAddress = $derived(new Map(stakes.value?.validators.map((v) => [v.address, v])));
	const nextIn = $derived((stakes.value?.nextPeriod ?? 0) - app.now);
	const ready = $derived(claimable(stakes.value));

	/** The stake that is being taken back. */
	let withdrawing = $state.raw<[validator: string, amount: string]>();
	let claiming = $state(false);
	const shown = (amount: string) => (hidden ? '••••••' : `${formatAmount(amount)} KISI`);
</script>

<Page title={t().stake.title} back={here('')}>
	<section>
		<p class="muted">{t().stake.delegated}</p>
		<p class="total numeric" data-testid="delegated">
			{hidden ? '••••••' : formatAmount(app.status?.delegated ?? '0')} <small>KISI</small>
		</p>
		{#if daily !== null && daily !== '0' && !hidden}
			<p class="small muted numeric">{t().stake.daily(formatAmount(daily, 2))}</p>
		{/if}
	</section>

	<StakingSoon stakes={stakes.value} />

	{#if paying}
		<Tiles
			columns={2}
			tiles={[
				{
					label: t().stake.apr,
					value: formatYearly(yearlyPercent(paying)),
					earns: true,
					note: t().stake.aprNote
				},
				{
					label: t().stake.next,
					value: nextIn > 0 ? t().stake.nextIn(formatDuration(nextIn)) : t().stake.nextSoon,
					note: t().stake.nextNote
				},
				{
					label: t().stake.rewards,
					value: formatAmount(paying.dailyRewards, 0),
					note: t().stake.rewardsNote
				},
				{
					label: t().stake.total,
					value: formatAmount(totalStake(paying), 0),
					note: t().stake.totalNote(formatInteger(active(paying).length))
				}
			]}
		/>
	{/if}

	{#if app.status?.staking && !app.status.syncing}
		<a class="button" href={here('/stake/delegate')}>{t().stake.delegate}</a>
	{/if}

	{#if ready !== null}
		<button class="button quiet" type="button" onclick={() => (claiming = true)}>
			{t().stake.claim(formatAmount(ready))}
		</button>
	{/if}

	{#if own?.delegations.length}
		<Group title={t().stake.mine}>
			{#each own.delegations as [validator, amount] (validator)}
				{const at = $derived(byAddress.get(validator))}
				<div class="own numeric">
					<div>
						<p class="who">{nameOf(validator)}</p>
						<p>{shown(amount)}</p>
						{#if paying && at}
							{#if at.votes > 0}
								<p class="small muted">
									{t().stake.apr}
									<b class="apr">{formatYearly(yearlyPercent(paying, at))}</b> · {t().stake.commission(at.commission)}
								</p>
							{:else}
								<p class="small error">{t().stake.idle}</p>
							{/if}
						{/if}
					</div>
					<button
						class="withdraw"
						type="button"
						aria-label={t().stake.withdrawFrom(nameOf(validator))}
						onclick={() => (withdrawing = [validator, amount])}>{t().stake.withdraw}</button
					>
				</div>
			{/each}
		</Group>
	{/if}

	{#if own?.unbonding.length}
		<Group title={t().stake.unbonding}>
			{#each own.unbonding as entry, i (i)}
				<Fact label={shown(entry.amount)}>
					{entry.ready === null
						? t().stake.ready
						: t().stake.readyIn(formatDuration(Math.max(60, entry.ready - app.now)))}
				</Fact>
			{/each}
		</Group>
	{/if}

	<Group>
		<Row label={t().stake.validators} icon="shield" href={here('/validator')} />
	</Group>

	<Group><StakingHelp stakes={stakes.value} /></Group>
</Page>

{#if withdrawing}
	{const [validator, amount] = $derived(withdrawing)}
	<WithdrawStake
		{validator}
		{amount}
		waitDays={waitDays(stakes.value)}
		onclose={() => (withdrawing = undefined)}
	/>
{/if}

{#if claiming && ready !== null}
	<ClaimStake amount={ready} onclose={() => (claiming = false)} />
{/if}

<style>
	.own {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		padding: 10px 0;
	}

	.who {
		font-weight: 600;
	}

	.withdraw {
		flex: none;
		min-height: 40px;
		padding: 0 16px;
		border-radius: 10px;
		background: var(--cell);
		font-weight: 600;
	}

	.total {
		overflow-wrap: anywhere;
		font-size: 34px;
		font-weight: 700;
		line-height: 1.2;
	}

	.total small {
		color: var(--muted);
		font-size: 17px;
		font-weight: 600;
	}
</style>
