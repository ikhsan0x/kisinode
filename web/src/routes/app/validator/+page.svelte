<script lang="ts">
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import {
		formatAgo,
		formatAmount,
		formatDecimal,
		formatInteger,
		formatPercent,
		formatYearly
	} from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import { yearlyPercent } from '#lib/stakes.ts';
	import AddressLink from '#lib/ui/AddressLink.svelte';
	import Disclosure from '#lib/ui/Disclosure.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Hexagon from '#lib/ui/Hexagon.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
	import StakingSoon from '#lib/ui/StakingSoon.svelte';
	import Tiles from '#lib/ui/Tiles.svelte';
	import { isRunning } from '#lib/validator.ts';

	const status = $derived(app.status);
	const validators = latest(() => app.call('validators'));
	const stakes = latest(() => app.call('stakes'), { timed: false });
	const staked = $derived(new Map(stakes.value?.validators.map((v) => [v.address, v])));
	/** Those with the most votes first, once these differ. */
	const sorted = $derived(
		(validators.value ?? []).toSorted((a, b) => votesOf(b.address) - votesOf(a.address))
	);
	/** Validators that do not decide now, but want to. */
	const others = $derived(
		(stakes.value?.validators ?? []).filter(
			({ address }) => !validators.value?.some((other) => other.address === address)
		)
	);
	const votesOf = (address: string) => staked.get(address)?.votes ?? 0;
	const blocks = $derived((validators.value ?? []).reduce((sum, { blocks }) => sum + blocks, 0));
</script>

<Page title={t().validator.title} back={resolve('/app/explore')} tab="explore">
	{#if status && validators.value}
		{#if status.staking}
			<Group>
				<Row
					icon="shield"
					label={t().runValidator.title}
					note={status.validator ? undefined : t().runValidator.intro}
					value={isRunning(status.validator) ? t().runValidator.votes : undefined}
					href={resolve('/app/validator/run')}
				/>
			</Group>
		{/if}
		<Tiles
			columns={2}
			tiles={[
				{
					label: t().validator.active,
					value: formatInteger(validators.value.length),
					note: t().validator.quorum
				},
				{ label: t().validator.slot, value: t().common.seconds(status.slotSeconds) },
				{ label: t().validator.counted, value: formatInteger(blocks) },
				{
					label: t().validator.share,
					value: formatPercent(1 - status.communityPercent / 100),
					note: t().validator.shareNote(formatPercent(status.communityPercent / 100))
				}
			]}
		/>
		<StakingSoon stakes={stakes.value} />
		{#if stakes.value?.rewardsFrom && votesOf(sorted[0].address) > 100 / 3}
			<Note>{t().validator.tooStrong}</Note>
		{/if}
		{#each sorted as validator, i (validator.address)}
			{const stake = $derived(staked.get(validator.address))}
			<section class="card">
				<div class="head">
					<Hexagon kind="b" size={22} />
					<h2>{t().validator.number(i + 1)}</h2>
					{#if validator.missing}
						<span class="state missing small">{t().validator.missing}</span>
					{:else if validator.turn}
						<span class="state small">{t().validator.turn}</span>
					{/if}
				</div>
				<p class="address"><AddressLink address={validator.address} copy /></p>
				<dl class="numeric">
					{#if stake}
						{#if stakes.value?.rewardsFrom}
							<div>
								<dt class="small muted">{t().stake.apr}</dt>
								<dd>{formatYearly(yearlyPercent(stakes.value, stake))}</dd>
							</div>
						{/if}
						<div>
							<dt class="small muted">{t().stake.title}</dt>
							<dd>{formatAmount(stake.stake, 0)} KISI</dd>
						</div>
						<div>
							<dt class="small muted">{t().validator.votes}</dt>
							<dd>{formatDecimal(stake.votes, 2)}%</dd>
						</div>
						<div>
							<dt class="small muted">{t().validator.commission}</dt>
							<dd>{stake.commission}%</dd>
						</div>
					{/if}
					<div>
						<dt class="small muted">{t().validator.proposed}</dt>
						<dd>
							{formatInteger(validator.blocks)}
							{#if blocks > 0}
								<span class="muted">({formatPercent(validator.blocks / blocks)})</span>
							{/if}
						</dd>
					</div>
					<div>
						<dt class="small muted">{t().validator.transactions}</dt>
						<dd>{formatInteger(validator.transactions)}</dd>
					</div>
					<div>
						<dt class="small muted">{t().validator.earned}</dt>
						<dd>{formatAmount(validator.earned)} KISI</dd>
					</div>
					<div>
						<dt class="small muted">{t().validator.lastSeen}</dt>
						<dd>
							{#if validator.lastSeen}
								<a href="{resolve('/app/block')}?n={validator.lastSeen[0]}">
									{formatInteger(validator.lastSeen[0])}
								</a>
								<span class="muted">{formatAgo(validator.lastSeen[1], app.now)}</span>
							{:else}
								–
							{/if}
						</dd>
					</div>
				</dl>
				{#if stake && status.staking}
					<a class="delegate" href="{resolve('/app/stake/delegate')}?v={validator.address}">
						{t().stake.delegate}
					</a>
				{/if}
			</section>
		{/each}
		{#if others.length > 0}
			<Group title={t().validator.others}>
				{#each others as validator (validator.address)}
					<div class="other numeric">
						<AddressLink address={validator.address} />
						<span class="muted">
							{validator.present
								? t().validator.next
								: `${formatAmount(validator.stake, 0)} KISI`}
						</span>
					</div>
				{/each}
			</Group>
		{/if}
		<Group>
			<Disclosure label={t().validator.howTitle}>
				<ul class="stack">
					{#each t().validator.how as text (text)}<li>{text}</li>{/each}
				</ul>
			</Disclosure>
		</Group>
		<Note>{t().explore.onlyRecent}</Note>
	{/if}
</Page>

<style>
	.head {
		display: flex;
		align-items: center;
		gap: 10px;
	}

	h2 {
		font-size: 16px;
		font-weight: 600;
	}

	.state {
		margin-left: auto;
		padding: 2px 9px;
		border-radius: 7px;
		background: var(--cell);
		font-weight: 600;
	}

	.missing {
		color: var(--red);
	}

	.address {
		margin: 2px 0 6px;
	}

	.delegate {
		display: inline-flex;
		align-items: center;
		min-height: 44px;
		margin-bottom: -10px;
		font-weight: 600;
		text-decoration: none;
	}

	.other {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		min-height: 46px;
	}

	dl {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
		gap: 10px 16px;
	}

	dd {
		font-weight: 600;
	}

	dd .muted {
		font-weight: 400;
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
