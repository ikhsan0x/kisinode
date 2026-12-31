<script lang="ts">
	/** What every node enforces now, and from the next upgrade on. */
	import { app } from '#lib/app.svelte.ts';
	import {
		formatClock,
		formatDay,
		formatDecimal,
		formatDuration,
		formatGwei,
		formatInteger,
		fromUnits
	} from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import { rpc } from '#lib/rpc.ts';
	import { docsPath } from '#lib/docs/paths.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import Fact from '#lib/ui/Fact.svelte';
	import Facts from '../Facts.svelte';
	import Panel from '../Panel.svelte';
	import { pick } from '../texts/index.ts';
	import * as texts from '../texts/network.ts';
	import type { NetworkRules, Upgrade } from './rules.ts';

	let { flex }: { flex?: string } = $props();

	const text = $derived(pick(texts));
	const status = $derived(app.status);
	const answer = latest(() => rpc.ask<NetworkRules>('kisi_getRules').catch(() => null), { timed: false });
	const rules = $derived(answer.value?.rules);
	/** Active before the first block that follows its rules, so the time counts. */
	const next = $derived(
		answer.value?.upgrades.find(({ active, time }) => !active && Number(time) > app.now)
	);
	const million = (gas: string | number) => text.million(formatDecimal(Number(gas) / 1e6));

	/** Such as `30 million, then 60 million`. */
	function changing(name: 'gasLimit' | 'gasTarget') {
		if (!rules) return '';
		const later = next?.rules?.[name] ?? rules[name];
		return later === rules[name]
			? million(rules[name])
			: text.then(million(rules[name]), million(later));
	}

	const changes = ({ extended, contracts, staking, rules }: Upgrade) =>
		[
			extended && text.brings.extended,
			contracts && text.brings.contracts,
			staking && text.brings.staking,
			rules && rules.gasLimit !== answer.value?.rules.gasLimit && text.brings.rules
		].filter((part) => part !== false && part !== null);
</script>

{#snippet aside()}<a class="link" href={docsPath(settings.language, 'kips')} target="_blank" rel="noreferrer">KIPs</a>{/snippet}

<Panel title={text.rules} {aside} {flex}>
	{#if rules}
		<Facts>
			<Fact label={text.gasLimit}>{changing('gasLimit')}</Fact>
			<Fact label={text.target}>{changing('gasTarget')}</Fact>
			<Fact label={text.size}>{formatDecimal(Number(rules.maxBlockSize) / 1000)} KB</Fact>
			<Fact label={text.slot}>{text.seconds(Number(rules.slotSeconds))}</Fact>
			<Fact label={text.lowest}>{formatGwei(fromUnits(BigInt(rules.minBaseFee)))}</Fact>
		</Facts>
		<div class="next">
			{#if next}
				<p class="name">
					{text.upgrade(
						formatDuration(Number(next.time) - app.now),
						formatInteger(Number(next.slot))
					)}
				</p>
				<p class="muted">
					{text.change(
						changes(next),
						`${formatDay(Number(next.time), app.now)}, ${formatClock(Number(next.time))}`
					)}
					{app.knowsUpgrade(Number(next.slot)) ? text.ready : text.notReady}
				</p>
			{:else}
				<p class="muted">{text.noUpgrade}</p>
			{/if}
		</div>
	{:else if status && answer.value === null}
		<Facts>
			<Fact label={text.gasLimit}>{million(status.gasLimit)}</Fact>
			<Fact label={text.size}>{formatDecimal(status.maxBlockLen / 1000)} KB</Fact>
			<Fact label={text.slot}>{text.seconds(status.slotSeconds)}</Fact>
		</Facts>
		<p class="small muted">{text.ownRules}</p>
	{:else}
		<p class="muted">{t().common.loading}</p>
	{/if}
</Panel>

<style>
	.next {
		margin-top: 12px;
		padding: 14px 16px;
		border-radius: 10px;
		background: var(--cell);
		font-size: 14px;
	}

	.name {
		margin-bottom: 4px;
		font-size: 15px;
		font-weight: 600;
	}
</style>
