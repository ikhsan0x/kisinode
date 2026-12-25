<script lang="ts">
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import {
		cleanAmount,
		formatAmount,
		formatDuration,
		formatInteger,
		formatYearly,
		fromUnits,
		nameOf,
		parseAmount,
		toUnits
	} from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import type { StakeRequest } from '#lib/node/types.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { active, dailyReward, totalStake, yearlyPercent } from '#lib/stakes.ts';
	import Disclosure from '#lib/ui/Disclosure.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
	import StakeDialog from '#lib/ui/StakeDialog.svelte';
	import StakingSoon from '#lib/ui/StakingSoon.svelte';
	import Tiles from '#lib/ui/Tiles.svelte';

	const stakes = latest(() => app.call('stakes'), { timed: false });
	const own = $derived(stakes.value?.own);
	const hidden = $derived(settings.stored.hideBalance);
	const daily = $derived(
		stakes.value?.rewardsFrom ? dailyReward(stakes.value, stakes.value.own.delegations) : null
	);
	const paying = $derived(stakes.value?.rewardsFrom ? stakes.value : null);
	const byAddress = $derived(new Map(stakes.value?.validators.map((v) => [v.address, v])));
	const nextIn = $derived((stakes.value?.nextPeriod ?? 0) - app.now);
	/** Round amounts of stake that are far enough from the one of today. */
	const examples = $derived.by(() => {
		if (!paying) return [];
		const digits = (toUnits(totalStake(paying)) * 2n / toUnits('1')).toString().length;
		return [`1${'0'.repeat(digits)}`, `1${'0'.repeat(digits + 1)}`];
	});
	const waitDays = $derived(Math.max(1, Math.round((stakes.value?.unbondingSeconds ?? 604_800) / 86_400)));
	const ready = $derived(own?.unbonding.filter((entry) => entry.ready === null) ?? []);
	const readySum = $derived(
		fromUnits(ready.reduce((sum, { amount }) => sum + toUnits(amount), 0n))
	);

	/** The stake that is being taken back, and how much of it. */
	let withdrawing = $state.raw<[validator: string, amount: string]>();
	let typed = $state('');
	let claiming = $state(false);
	const part = $derived(parseAmount(typed));
	const tooMuch = $derived(!!withdrawing && part !== null && toUnits(part) > toUnits(withdrawing[1]));
	const request = $derived<StakeRequest>({
		undelegate: [withdrawing?.[0] ?? '', tooMuch ? null : part]
	});
	const shown = (amount: string) => (hidden ? '••••••' : `${formatAmount(amount)} KISI`);
</script>

<Page title={t().stake.title} back={resolve('/app')}>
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
		<a class="button" href={resolve('/app/stake/delegate')}>{t().stake.delegate}</a>
	{/if}

	{#if ready.length > 0}
		<button class="button quiet" type="button" onclick={() => (claiming = true)}>
			{t().stake.claim(formatAmount(readySum))}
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
									{formatYearly(yearlyPercent(paying, at))} · {t().stake.commission(at.commission)}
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
						onclick={() => {
							typed = '';
							withdrawing = [validator, amount];
						}}>{t().stake.withdraw}</button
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
		<Row label={t().stake.validators} icon="shield" href={resolve('/app/validator')} />
	</Group>

	<Group>
		<Disclosure label={t().stake.howTitle}>
			<ul class="stack">
				{#each t().stake.how(waitDays) as text (text)}<li>{text}</li>{/each}
			</ul>
		</Disclosure>
		{#if paying}
			<Disclosure label={t().stake.aprTitle}>
				<ul class="stack">
					{#each t().stake.aprHow as text (text)}<li>{text}</li>{/each}
				</ul>
				<div class="examples">
					<Fact label={t().stake.aprNow(formatAmount(totalStake(paying), 0))}>
						{formatYearly(yearlyPercent(paying))}
					</Fact>
					{#each examples as total (total)}
						<Fact label={t().stake.aprAt(formatInteger(total))}>
							{formatYearly(yearlyPercent(paying, undefined, total))}
						</Fact>
					{/each}
				</div>
			</Disclosure>
		{/if}
	</Group>
</Page>

{#if withdrawing}
	{const [validator, amount] = $derived(withdrawing)}
	<StakeDialog
		title={t().stake.withdrawTitle}
		submit={t().stake.withdraw}
		{request}
		onclose={() => (withdrawing = undefined)}
	>
		{#snippet facts()}
			<Fact label={t().stake.validator}>{nameOf(validator)}</Fact>
			<Fact label={t().send.amount}>
				{part === null || tooMuch
					? `${t().common.all}, ${formatAmount(amount)} KISI`
					: `${formatAmount(part, 18)} KISI`}
			</Fact>
		{/snippet}
		<div>
			<label class="label" for="part">{t().stake.howMuch}</label>
			<input
				id="part"
				class="field"
				inputmode="decimal"
				autocomplete="off"
				placeholder={formatAmount(amount)}
				value={typed}
				oninput={(event) => {
					typed = cleanAmount(event.currentTarget.value);
					event.currentTarget.value = typed;
				}}
			/>
		</div>
		<p class="small muted">{t().stake.wait(waitDays)}</p>
	</StakeDialog>
{/if}

{#if claiming}
	<StakeDialog
		title={t().stake.claim(formatAmount(readySum))}
		submit={t().stake.claimNow}
		request="withdraw"
		onclose={() => (claiming = false)}
	/>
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

	.examples {
		margin-top: 6px;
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

	ul {
		gap: 8px;
	}

	li {
		padding-left: 14px;
		border-left: 2px solid var(--line);
	}
</style>
