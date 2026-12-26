<script lang="ts">
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import Facts from '#lib/desktop/Facts.svelte';
	import Panel from '#lib/desktop/Panel.svelte';
	import ValidatorState from '#lib/desktop/ValidatorState.svelte';
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as texts from '#lib/desktop/texts/staking.ts';
	import { Delegation } from '#lib/delegation.svelte.ts';
	import {
		formatAmount,
		formatDecimal,
		formatUptime,
		formatYearly,
		nameOf
	} from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import { MAX_TARGETS, waitDays, yearlyPercent } from '#lib/stakes.ts';
	import DelegateStake from '#lib/ui/DelegateStake.svelte';
	import DeviceName from '#lib/ui/DeviceName.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import StakeAmount from '#lib/ui/StakeAmount.svelte';
	import StakingSoon from '#lib/ui/StakingSoon.svelte';
	import { uptimes } from '#lib/uptimes.svelte.ts';
	import { here } from '#lib/view.ts';

	const text = $derived(pick(texts));
	const words = $derived(t().validator);
	const delegation = new Delegation(page.url.searchParams.get('v'));
	const { amount, chosen, daily, ready, stakes } = $derived(delegation);
	const working = latest(() => app.call('validators'));
	const reliability = uptimes();
	const paying = $derived(stakes?.rewardsFrom ? stakes : null);
	const tooMany = $derived(chosen.length > MAX_TARGETS);
	/** The first one gets what cannot be divided, so the last one tells what is common. */
	const each = $derived(delegation.parts.at(-1)?.[1]);
	let reviewing = $state(false);
</script>

<Page title={t().stake.delegateTitle} back={here('/stake')} wide>
	<StakingSoon {stakes} />
	<div class="columns">
		<Panel title={t().stake.spread}>
			<div class="scroller">
				<table class="table">
					<thead>
						<tr>
							<th scope="col">{t().stake.validator}</th>
							<th scope="col" class="right">{words.votes}</th>
							<th scope="col" class="right">{words.commission}</th>
							<th scope="col" class="right">{t().stake.apr}</th>
							{#if reliability.value?.size}
								<th scope="col" class="right" title={words.uptimeNote}>
									{words.uptime}, {words.week}
								</th>
								<th scope="col" title={words.deviceNote}>{words.runsOn}</th>
							{/if}
							<th scope="col">{text.state}</th>
						</tr>
					</thead>
					<tbody>
						{#each delegation.validators as validator (validator.address)}
							{const { address, votes, commission } = $derived(validator)}
							{const uptime = $derived(reliability.value?.get(address))}
							{const work = $derived(working.value?.find((other) => other.address === address))}
							<tr>
								<th scope="row">
									<label>
										<input
											type="checkbox"
											checked={chosen.includes(address)}
											onchange={() => delegation.toggle(address)}
										/>
										<span class={{ mono: nameOf(address).includes('…') }}>{nameOf(address)}</span>
									</label>
								</th>
								<td class="right">{formatDecimal(votes, 1)}%</td>
								<td class="right">{commission}%</td>
								<td class="right apr">
									{paying ? formatYearly(yearlyPercent(paying, validator)) : '–'}
								</td>
								{#if reliability.value?.size}
									<td class="right">{formatUptime(uptime?.week ?? null)}</td>
									<td class="muted">
										{#if uptime}<DeviceName device={uptime.device} />{:else}–{/if}
									</td>
								{/if}
								<td><ValidatorState stake={validator} {work} /></td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
			<div class="note"><Note>{t().stake.spreadNote}</Note></div>
		</Panel>
		<Panel title={text.summary}>
			<form
				class="stack"
				onsubmit={(event) => {
					event.preventDefault();
					reviewing = ready;
				}}
			>
				<StakeAmount {delegation} />
				<Facts>
					<Fact label={t().stake.validators}>
						<span class={{ error: tooMany }}>
							{text.chosen(chosen.length, MAX_TARGETS)}
						</span>
					</Fact>
					<Fact label={text.each}>
						{amount !== null && each ? `${formatAmount(each)} KISI` : '–'}
					</Fact>
					{#if paying}
						<Fact label={t().stake.reward}>
							{ready && daily !== '0' ? t().stake.perDay(formatAmount(daily, 2)) : '–'}
						</Fact>
					{/if}
				</Facts>
				{#if tooMany}
					<p class="small error" role="alert">
						{t().stake.tooMany(MAX_TARGETS)}
					</p>
				{/if}
				<button class="button" disabled={!ready}>
					{app.status?.syncing ? t().send.busy : t().send.review}
				</button>
				<p class="small muted">{t().stake.risk(waitDays(stakes))}</p>
			</form>
		</Panel>
	</div>
</Page>

{#if reviewing}
	<DelegateStake {delegation} onclose={() => (reviewing = false)} />
{/if}

<style>
	.columns {
		--columns: minmax(0, 2.17fr) minmax(300px, 1fr);
		align-items: start;
	}

	label {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 30px;
		white-space: nowrap;
		cursor: pointer;
	}

	input {
		width: 20px;
		height: 20px;
		accent-color: var(--on);
	}

	.note {
		margin-top: 14px;
	}
</style>
