<script lang="ts">
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import {
		cleanAmount,
		formatAmount,
		formatDuration,
		fromUnits,
		nameOf,
		parseAmount,
		toUnits
	} from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import type { StakeRequest } from '#lib/node/types.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { dailyReward } from '#lib/stakes.ts';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
	import StakeDialog from '#lib/ui/StakeDialog.svelte';
	import StakingSoon from '#lib/ui/StakingSoon.svelte';

	const stakes = latest(() => app.call('stakes'), { timed: false });
	const own = $derived(stakes.value?.own);
	const hidden = $derived(settings.stored.hideBalance);
	const daily = $derived(
		stakes.value?.rewardsFrom ? dailyReward(stakes.value, stakes.value.own.delegations) : null
	);
	const waitDays = $derived(Math.max(1, Math.round((stakes.value?.unbondingSeconds ?? 604_800) / 86_400)));
	const ready = $derived(own?.unbonding.filter((entry) => entry.ready === null) ?? []);
	const readySum = $derived(
		fromUnits(ready.reduce((sum, { amount }) => sum + toUnits(amount), 0n))
	);

	/** The stake that is being taken back, and how much of it. */
	let taking = $state.raw<[validator: string, amount: string]>();
	let typed = $state('');
	let withdrawing = $state(false);
	const part = $derived(parseAmount(typed));
	const tooMuch = $derived(!!taking && part !== null && toUnits(part) > toUnits(taking[1]));
	const request = $derived<StakeRequest>({
		undelegate: [taking?.[0] ?? '', tooMuch ? null : part]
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

	{#if app.status?.staking && !app.status.syncing}
		<a class="button" href={resolve('/app/stake/delegate')}>{t().stake.delegate}</a>
	{/if}

	{#if ready.length > 0}
		<button class="button second" type="button" onclick={() => (withdrawing = true)}>
			{t().stake.withdraw(formatAmount(readySum))}
		</button>
	{/if}

	{#if own?.delegations.length}
		<Group title={t().stake.mine}>
			{#each own.delegations as [validator, amount] (validator)}
				<Row
					label={nameOf(validator)}
					value={shown(amount)}
					onclick={() => {
						typed = '';
						taking = [validator, amount];
					}}
				/>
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

	<section class="card stack">
		<h2>{t().stake.howTitle}</h2>
		<ul class="stack">
			{#each t().stake.how(waitDays) as text (text)}<li>{text}</li>{/each}
		</ul>
	</section>
</Page>

{#if taking}
	{const [validator, amount] = $derived(taking)}
	<StakeDialog
		title={t().stake.takeBack}
		submit={t().stake.takeBackNow}
		{request}
		onclose={() => (taking = undefined)}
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

{#if withdrawing}
	<StakeDialog
		title={t().stake.withdraw(formatAmount(readySum))}
		submit={t().stake.withdrawNow}
		request="withdraw"
		onclose={() => (withdrawing = false)}
	/>
{/if}

<style>
	h2 {
		font-size: 16px;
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

	ul {
		gap: 8px;
	}

	li {
		padding-left: 14px;
		border-left: 2px solid var(--line);
	}
</style>
