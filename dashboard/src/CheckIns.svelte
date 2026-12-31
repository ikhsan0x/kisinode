<script lang="ts">
	import { node } from './api.svelte';
	import { byDay, formatPercent, hourOf } from './format';
	import { settings, t } from './texts.svelte';
	import type { State } from './types';
	import Week from './Week.svelte';

	let { state }: { state: State } = $props();

	const { uptime } = $derived(node);
	const shares = $derived([
		[t().week.day, uptime?.day],
		[t().week.sevenDays, uptime?.week],
		[t().week.month, uptime?.month]
	] as const);
	const missed = $derived(
		uptime
			? byDay(uptime.hours, hourOf(state.now, state.staking), state.staking.periodSeconds)
					.flat()
					.filter(({ seen }) => seen === '0')
					.reverse()
			: []
	);
	const when = (start: number) =>
		new Date(start * 1000).toLocaleString(settings.language, { weekday: 'long', day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit' });
</script>

<ul class="panel shares">
	{#each shares as [name, share] (name)}
		<li>
			<p class="muted">{name}</p>
			<p class="value numeric">{share == null ? '–' : formatPercent(share, settings.language)}</p>
		</li>
	{/each}
</ul>
<section class="panel">
	<Week staking={state.staking} now={state.now} {uptime} plain />
</section>
<section class="panel">
	<h2>{t().week.missedTitle}</h2>
	{#if missed.length > 0}
		<ul class="missed">
			{#each missed as { start } (start)}<li>{when(start)}</li>{/each}
		</ul>
	{:else if uptime}
		<p class="none">{t().week.noneMissed}</p>
	{/if}
	<p class="muted">{t().week.why}</p>
</section>

<style>
	.shares {
		display: grid;
		grid-template-columns: repeat(3, 1fr);
		gap: 12px;
	}

	.value {
		font-size: 26px;
		font-weight: 700;
	}

	.missed,
	.none {
		margin: 8px 0 14px;
	}

	.missed {
		columns: 260px;
	}

	.missed li {
		padding: 5px 0;
		break-inside: avoid;
	}
</style>
