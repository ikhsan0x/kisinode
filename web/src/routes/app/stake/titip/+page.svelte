<script lang="ts">
	import { SvelteSet } from 'svelte/reactivity';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import {
		cleanAmount,
		formatAmount,
		formatDecimal,
		formatInteger,
		nameOf,
		parseAmount,
		toUnits
	} from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { MAX_TARGETS, active, dailyReward, spread } from '#lib/stakes.ts';
	import Fact from '#lib/ui/Fact.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import StakeDialog from '#lib/ui/StakeDialog.svelte';
	import StakingSoon from '#lib/ui/StakingSoon.svelte';

	/** The only validator that is chosen at first, if the user comes from its page. */
	const wanted = page.url.searchParams.get('v');

	const stakes = latest(() => app.call('stakes'), { timed: false });
	const validators = $derived(stakes.value?.validators ?? []);
	/** Those that the user has switched on or off. */
	const changed = new SvelteSet<string>();
	const usual = $derived.by(() => {
		if (!stakes.value) return new Set<string>();
		const all = active(stakes.value).map(({ address }) => address);
		return new Set(wanted ? [wanted] : all.slice(0, MAX_TARGETS));
	});
	const chosen = $derived(
		validators
			.map(({ address }) => address)
			.filter((address) => usual.has(address) !== changed.has(address))
			.sort()
	);

	let typed = $state('');
	let reviewing = $state(false);
	const amount = $derived(parseAmount(typed));
	const max = $derived(app.status?.maxStake ?? '0');
	const missing = $derived(amount !== null && toUnits(amount) > toUnits(max));
	const parts = $derived(amount === null ? [] : spread(amount, chosen));
	const tooSmall = $derived(parts.some(([, part]) => toUnits(part) < toUnits('1')));
	const daily = $derived(
		stakes.value && parts.length > 0 ? dailyReward(stakes.value, parts, true) : '0'
	);
	const ready = $derived(
		amount !== null &&
			toUnits(amount) > 0n &&
			!missing &&
			!tooSmall &&
			chosen.length > 0 &&
			chosen.length <= MAX_TARGETS &&
			!!app.status?.staking &&
			!app.status.syncing
	);

	function toggle(address: string) {
		if (!changed.delete(address)) changed.add(address);
	}
</script>

{#snippet footer()}
	{#if daily !== '0' && stakes.value?.rewardsFrom && ready}
		<p class="small muted numeric">{t().stake.daily(formatAmount(daily, 2))}</p>
	{/if}
	<button class="button" type="button" disabled={!ready} onclick={() => (reviewing = true)}>
		{app.status?.syncing ? t().send.busy : t().send.review}
	</button>
{/snippet}

<Page title={t().stake.delegateTitle} back={resolve('/app/stake')} {footer}>
	<StakingSoon stakes={stakes.value} />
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
					typed = cleanAmount(event.currentTarget.value);
					event.currentTarget.value = typed;
				}}
			/>
			<button
				type="button"
				onclick={() => (typed = max.replace('.', settings.stored.decimal))}>{t().common.all}</button
			>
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

	<section>
		<h2 class="label">{t().stake.spread}</h2>
		<ul>
			{#each validators as validator (validator.address)}
				{const on = $derived(chosen.includes(validator.address))}
				{const part = $derived(parts.find(([address]) => address === validator.address)?.[1])}
				<li>
					<label>
						<input type="checkbox" checked={on} onchange={() => toggle(validator.address)} />
						<span class="who">
							<span class="name">{nameOf(validator.address)}</span>
							<span class="small muted numeric">
								{validator.votes > 0
									? t().stake.votes(formatDecimal(validator.votes, 1))
									: t().stake.notActive}
								· {t().stake.commission(validator.commission)}
							</span>
						</span>
						{#if part}<span class="part numeric">{formatAmount(part, 2)}</span>{/if}
					</label>
				</li>
			{/each}
		</ul>
		{#if chosen.length > MAX_TARGETS}
			<p class="small error">{t().stake.tooMany(MAX_TARGETS)}</p>
		{/if}
	</section>
	<Note>{t().stake.spreadNote}</Note>
</Page>

{#if reviewing && amount !== null}
	<StakeDialog
		title={t().stake.delegateTitle}
		submit={t().stake.confirm}
		request={{ delegate: parts }}
		onclose={() => (reviewing = false)}
	>
		{#snippet facts()}
			<Fact label={t().send.amount}>{formatAmount(amount, 18)} KISI</Fact>
			<Fact label={t().stake.validator}>
				{chosen.length === 1 ? nameOf(chosen[0]) : t().stake.parts(formatInteger(chosen.length))}
			</Fact>
			{#if stakes.value?.rewardsFrom}
				<Fact label={t().stake.reward}>{t().stake.perDay(formatAmount(daily, 2))}</Fact>
			{/if}
		{/snippet}
		<p class="small muted">
			{t().stake.risk(Math.round((stakes.value?.unbondingSeconds ?? 604_800) / 86_400))}
		</p>
	</StakeDialog>
{/if}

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

	ul {
		padding: 0 14px;
		border-radius: 12px;
		background: var(--panel);
	}

	li + li {
		border-top: 1px solid var(--line);
	}

	li label {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 54px;
		cursor: pointer;
	}

	li input {
		width: 20px;
		height: 20px;
		accent-color: var(--on);
	}

	.who {
		flex: 1;
		min-width: 0;
	}

	.who > span {
		display: block;
	}

	.name {
		font-weight: 500;
	}

	.part {
		font-weight: 600;
	}
</style>
