<script lang="ts">
	/** The way to a validator of one's own, or how the one of this wallet is doing. */
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { StakesView } from '#lib/node/types.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import Fact from '#lib/ui/Fact.svelte';
	import Hexagon from '#lib/ui/Hexagon.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import { roleOf } from '#lib/validator.ts';
	import { here } from '#lib/view.ts';
	import Facts from './Facts.svelte';
	import Panel from './Panel.svelte';
	import { pick } from './texts/index.ts';
	import * as texts from './texts/staking.ts';

	let { stakes }: { stakes: StakesView | null | undefined } = $props();

	const text = $derived(pick(texts).run);
	const own = $derived(app.status?.validator);
	const hidden = $derived(settings.stored.hideBalance);
</script>

{#if own}
	<Panel title={text.yours}>
		<p class="state">
			<Hexagon kind={own.state === 'votes' ? 'b' : '-'} size={22} />
			{own.banned ? t().runValidator.banned : (roleOf(own) ?? t().runValidator.off)}
		</p>
		<Facts>
			<Fact label={t().runValidator.stake}>{formatAmount(own.stake, 2)} KISI</Fact>
			<Fact label={t().validator.commission}>{own.commission}%</Fact>
		</Facts>
		<a class="button line" href={here('/validator/run')}>{text.open}</a>
	</Panel>
{:else}
	<Panel title={text.title}>
		<Facts>
			<Fact label={text.needed}>{text.ofStake(formatAmount(stakes?.minStake ?? '1000'))}</Fact>
			<Fact label={text.has}>
				{text.available(hidden ? '••••••' : formatAmount(app.status?.available ?? '0', 2))}
			</Fact>
			<Fact label={text.reward}>{text.commission}</Fact>
		</Facts>
		<p class="muted text">{text.text}</p>
		<a class="button line" href={here('/validator/run')}>
			<Icon name="play" size={18} width={1.8} />{text.start}
		</a>
		<a class="server" href={t().runValidator.serverPath}>{t().runValidator.server}</a>
	</Panel>
{/if}

<style>
	.state {
		display: flex;
		align-items: center;
		gap: 10px;
		margin-bottom: 6px;
		font-weight: 600;
	}

	.text {
		margin-top: 8px;
		font-size: 14px;
	}

	.server {
		display: flex;
		align-items: center;
		justify-content: center;
		min-height: 44px;
		margin-top: 4px;
		font-size: 14px;
	}

	.button {
		min-height: 44px;
		margin-top: 14px;
		border-radius: 11px;
		font-size: 15px;
	}
</style>
