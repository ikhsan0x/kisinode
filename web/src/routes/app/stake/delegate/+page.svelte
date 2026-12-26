<script lang="ts">
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import { Delegation } from '#lib/delegation.svelte.ts';
	import { formatAmount, formatDecimal, nameOf } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { MAX_TARGETS } from '#lib/stakes.ts';
	import { here } from '#lib/view.ts';
	import DelegateStake from '#lib/ui/DelegateStake.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import StakeAmount from '#lib/ui/StakeAmount.svelte';
	import StakingSoon from '#lib/ui/StakingSoon.svelte';

	const delegation = new Delegation(page.url.searchParams.get('v'));
	const { chosen, daily, ready, stakes } = $derived(delegation);
	let reviewing = $state(false);
</script>

{#snippet footer()}
	{#if daily !== '0' && stakes?.rewardsFrom && ready}
		<p class="small muted numeric">{t().stake.daily(formatAmount(daily, 2))}</p>
	{/if}
	<button class="button" type="button" disabled={!ready} onclick={() => (reviewing = true)}>
		{app.status?.syncing ? t().send.busy : t().send.review}
	</button>
{/snippet}

<Page title={t().stake.delegateTitle} back={here('/stake')} {footer}>
	<StakingSoon {stakes} />
	<StakeAmount {delegation} />

	<section>
		<h2 class="label">{t().stake.spread}</h2>
		<ul>
			{#each delegation.validators as validator (validator.address)}
				{const on = $derived(chosen.includes(validator.address))}
				{const part = $derived(delegation.partOf(validator.address))}
				<li>
					<label>
						<input type="checkbox" checked={on} onchange={() => delegation.toggle(validator.address)} />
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

{#if reviewing}
	<DelegateStake {delegation} onclose={() => (reviewing = false)} />
{/if}

<style>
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
