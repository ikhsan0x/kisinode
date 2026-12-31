<script lang="ts">
	/** What the validator does right now, as one sentence, and the one thing to do about it. */
	import { hexagon } from '../../web/src/lib/ui/hexagon';
	import { settings, span, t } from './texts.svelte';
	import type { Action, State } from './types';

	interface Props {
		state: State;
		onact: (kind: Action['kind']) => void;
	}

	let { state, onact }: Props = $props();

	const { node, phase, last } = $derived(state);
	/** What keeps it from voting goes first. */
	const says = $derived.by(() => {
		if (node.outdated) return t().outdated;
		if (!state.wallet) return t().noWallet;
		if (phase === 'sameKey' || phase === 'banned') return t().phase[phase];
		if (node.peers === 0) return t().alone;
		if (node.syncing) return t().syncing(new Intl.NumberFormat(settings.language).format(node.height));
		// Its stake is enough, so it only has to wait for its next check-in
		const { validator, staking } = state;
		if (phase === 'idle' && validator && BigInt(validator.stake) >= BigInt(staking.minStake)) return t().soon;
		return t().phase[phase];
	});
	const works = $derived(says === t().phase.votes);
	const wrong = $derived(
		node.outdated || node.peers === 0 || phase === 'sameKey' || phase === 'banned'
	);
	const left = $derived(state.staking.nextPeriod - state.now);
	const elects = $derived(['waits', 'leaving', 'idle'].includes(phase) && state.staking.rewardsFrom !== null);
	/** Old results are not news anymore. */
	const news = $derived(last && (last.state === 'waiting' || state.now - last.time < 300) ? last : null);
</script>

<div aria-live="polite">
	<h2 class={{ wrong }}>
		<svg viewBox="0 0 28 32" aria-hidden="true" class={{ works, wrong }}>
			<path d={hexagon(14, 16, 14)} />
		</svg>
		{says.title}
	</h2>
	<p class="text">{says.text}</p>
	{#if elects}
		<p>{left > 0 ? t().next(span(left)) : t().nextBlock}</p>
	{/if}
	<p class="muted">
		{t().block(new Intl.NumberFormat(settings.language).format(node.height), t().ago(span(state.now - node.blockTime)))}<br />
		{t().peers(node.peers)}
	</p>
	{#if news}
		<p class={['news', { bad: news.state === 'failed' }]}>
			{t().action[news.kind].title}: {t().last[news.state]}{news.message ? `. ${news.message}` : ''}
		</p>
	{/if}
	{#if ['idle', 'waits', 'listening', 'votes'].includes(phase)}
		<button class="button quiet" onclick={() => onact('stop')}>{t().action.stop.title}</button>
	{:else if phase === 'leaving' || phase === 'stopped'}
		<button class="button" onclick={() => onact('start')}>{t().action.start.title}</button>
	{/if}
</div>

<style>
	div {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 14px;
		min-width: 0;
	}

	h2 {
		display: flex;
		align-items: baseline;
		gap: 0.35em;
		font-size: clamp(26px, 3vw, 34px);
		font-weight: 700;
		line-height: 1.08;
		letter-spacing: -0.02em;
		text-wrap: balance;
	}

	h2.wrong {
		color: var(--red);
	}

	svg {
		flex: none;
		width: 0.62em;
		fill: none;
		stroke: var(--edge);
		stroke-width: 3;
		overflow: visible;
	}

	.works {
		fill: var(--block);
		stroke: none;
	}

	svg.wrong {
		stroke: var(--red);
	}

	.text {
		font-size: 17px;
	}

	.news {
		padding-left: 12px;
		border-left: 3px solid var(--mine);
	}

	.news.bad {
		border-color: var(--red);
	}
</style>
