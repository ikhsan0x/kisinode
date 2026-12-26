<script lang="ts">
	/** Everybody who is or wants to be a validator. Each row opens to tell more. */
	import { app } from '#lib/app.svelte.ts';
	import {
		formatAgo,
		formatAmount,
		formatDecimal,
		formatInteger,
		formatUptime,
		formatYearly,
		nameOf
	} from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import type { StakesView } from '#lib/node/types.ts';
	import { yearlyPercent } from '#lib/stakes.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import DeviceName from '#lib/ui/DeviceName.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Meter from '#lib/ui/Meter.svelte';
	import UptimeFacts from '#lib/ui/UptimeFacts.svelte';
	import UptimeStrip from '#lib/ui/UptimeStrip.svelte';
	import { uptimes } from '#lib/uptimes.svelte.ts';
	import { here } from '#lib/view.ts';
	import ValidatorState from './ValidatorState.svelte';
	import { pick } from './texts/index.ts';
	import * as texts from './texts/staking.ts';

	let { stakes }: { stakes: StakesView | null | undefined } = $props();

	/** Hours of the strips, in a row and in the details. */
	const SHORT = 48;
	const LONG = 168;

	const text = $derived(pick(texts));
	const words = $derived(t().validator);
	const working = latest(() => app.call('validators'));
	const reliability = uptimes();
	const paying = $derived(stakes?.rewardsFrom ? stakes : null);

	const rows = $derived.by(() => {
		const work = new Map(working.value?.map((validator) => [validator.address, validator]));
		const staked = new Map(stakes?.validators.map((validator) => [validator.address, validator]));
		// Without stakes, the first validators are all there are
		return [...new Set([...staked.keys(), ...work.keys()])].map((address) => ({
			address,
			stake: staked.get(address),
			work: work.get(address),
			uptime: reliability.value?.get(address)
		}));
	});
	/** Its columns are missing if KisiScan does not answer. */
	const measured = $derived(!!reliability.value?.size);
	const columns = $derived(measured ? 9 : 7);

	let open = $state<string>();
	const toggle = (address: string) => (open = open === address ? undefined : address);
</script>

{#snippet delegate(address: string)}
	{#if app.status?.staking}
		<a
			class="button quiet fit small"
			href="{here('/stake/delegate')}?v={address}"
			aria-label={text.delegateTo(nameOf(address))}>{t().stake.delegate}</a
		>
	{/if}
{/snippet}

<div class="scroller">
	<table class="table">
		<thead>
			<tr>
				<th scope="col">{t().stake.validator}</th>
				<th scope="col" class="right">{t().stake.title}</th>
				<th scope="col" class="right">{words.votes}</th>
				<th scope="col" class="right optional">{words.commission}</th>
				<th scope="col" class="right">{t().stake.apr}</th>
				{#if measured}
					<th scope="col" title={words.uptimeNote}>{words.uptime}, {words.week}</th>
					<th scope="col" title={words.deviceNote}>{words.runsOn}</th>
				{/if}
				<th scope="col">{text.state}</th>
				<th scope="col"></th>
			</tr>
		</thead>
		<tbody>
			{#each rows as { address, stake, work, uptime }, i (address)}
				{const isOpen = $derived(open === address)}
				<!-- The button in the first cell does the same, also with the keyboard -->
				<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
				<tr
					class={['row', { isOpen }]}
					onclick={(event) => {
						if (!(event.target as Element).closest('a, button')) toggle(address);
					}}
				>
					<th scope="row">
						<button
							class="name"
							type="button"
							aria-expanded={isOpen}
							aria-label={text.details(nameOf(address))}
							onclick={() => toggle(address)}
						>
							<span class="arrow"><Icon name="next" size={16} /></span>
							<span class="muted">{i + 1}</span>
							<span class={['who', { mono: nameOf(address).includes('…') }]}>{nameOf(address)}</span>
						</button>
					</th>
					<td class="right">{stake ? formatAmount(stake.stake, 0) : '–'}</td>
					<td class="right">
						{#if stake}
							<span class="votes">
								{formatDecimal(stake.votes, 1)}%
								<span class="meter">
									{#if stake.votes > 0}<Meter share={stake.votes / 100} />{/if}
								</span>
							</span>
						{:else}–{/if}
					</td>
					<td class="right optional">{stake ? `${stake.commission}%` : '–'}</td>
					<td class="right apr">
						{paying && stake ? formatYearly(yearlyPercent(paying, stake)) : '–'}
					</td>
					{#if measured}
						<td>
							{#if uptime}
								<span class="uptime">
									<span class="share">{formatUptime(uptime.week)}</span>
									<span class="strip">
										<span><UptimeStrip hours={uptime.hours} count={SHORT} {stakes} /></span>
									</span>
								</span>
							{:else}–{/if}
						</td>
						<td class="muted device">
							{#if uptime}<DeviceName device={uptime.device} />{:else}–{/if}
						</td>
					{/if}
					<td><ValidatorState {stake} {work} /></td>
					<td class="right">{@render delegate(address)}</td>
				</tr>
				{#if isOpen}
					<tr class="more">
						<td colspan={columns}>
							<div class="details">
								{#if uptime}
									<section><UptimeFacts {uptime} count={LONG} {stakes} /></section>
								{/if}
								<section>
									<p class="small muted">{text.address}</p>
									<p class="address">
										<AddressText {address} /><CopyButton text={address} label={nameOf(address)} bare />
									</p>
									<dl class="numeric">
										{#if stake}
											<div>
												<dt class="small muted">{t().stake.title}</dt>
												<dd>{formatAmount(stake.stake, 0)} KISI</dd>
											</div>
											<div>
												<dt class="small muted">{words.votes}</dt>
												<dd>{formatDecimal(stake.votes, 2)}%</dd>
											</div>
											<div>
												<dt class="small muted">{words.commission}</dt>
												<dd>{stake.commission}%</dd>
											</div>
										{/if}
										{#if work}
											<div>
												<dt class="small muted">{words.proposed}</dt>
												<dd>{formatInteger(work.blocks)}</dd>
											</div>
											<div>
												<dt class="small muted">{words.transactions}</dt>
												<dd>{formatInteger(work.transactions)}</dd>
											</div>
											<div>
												<dt class="small muted">{words.earned}</dt>
												<dd>{formatAmount(work.earned)} KISI</dd>
											</div>
											{#if work.lastSeen}
												<div>
													<dt class="small muted">{words.lastSeen}</dt>
													<dd>
														<a href="{here('/block')}?n={work.lastSeen[0]}">
															{formatInteger(work.lastSeen[0])}
														</a>
														<span class="muted">{formatAgo(work.lastSeen[1], app.now)}</span>
													</dd>
												</div>
											{/if}
										{/if}
									</dl>
									{#if work}<p class="small muted">{text.counted}</p>{/if}
								</section>
							</div>
						</td>
					</tr>
				{/if}
			{/each}
		</tbody>
	</table>
</div>

<style>
	.row {
		cursor: pointer;
	}

	.row:hover .name {
		color: var(--accent);
	}

	.isOpen > * {
		border-bottom-color: transparent !important;
	}

	.name {
		display: flex;
		align-items: center;
		gap: 8px;
		min-height: 38px;
		font-weight: 500;
		white-space: nowrap;
	}

	.who {
		max-width: 170px;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.arrow {
		display: flex;
		margin-left: -4px;
		color: var(--muted);
	}

	.isOpen .arrow {
		rotate: 90deg;
	}

	.votes,
	.uptime {
		display: flex;
		align-items: center;
		gap: 10px;
	}

	.votes {
		justify-content: flex-end;
	}

	.meter {
		width: 52px;
		height: 6px;
		border-radius: 3px;
		background: var(--cell);
	}

	.share {
		min-width: 46px;
	}

	/* With less room, only the last hours can be seen */
	.strip {
		display: flex;
		justify-content: flex-end;
		width: 144px;
		overflow: hidden;
	}

	.strip span {
		flex: none;
		width: 144px;
		height: 20px;
	}

	.device {
		min-width: 120px;
	}

	.right a {
		text-decoration: none;
	}

	.more > td {
		padding: 0 0 18px !important;
	}

	.details {
		display: flex;
		flex-wrap: wrap;
		gap: 20px 32px;
		padding: 16px 18px;
		border-radius: 12px;
		background: var(--ground);
	}

	.details section {
		flex: 1 1 380px;
		min-width: 0;
	}

	.address {
		display: flex;
		align-items: center;
		gap: 12px;
		margin-bottom: 6px;
	}

	dl {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
		gap: 10px 16px;
		margin-bottom: 10px;
	}

	dd {
		font-weight: 600;
	}

	dd .muted {
		font-weight: 400;
	}

	@media (max-width: 1240px) {
		.meter,
		.optional {
			display: none;
		}

		.strip {
			width: 72px;
		}
	}
</style>
