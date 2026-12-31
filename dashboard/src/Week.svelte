<script lang="ts">
	/** Every hour of the last week as a cell of the lattice, one row per day. */
	import { hexagon } from '../../web/src/lib/ui/hexagon';
	import { byDay, formatPercent, hourOf } from './format';
	import { settings, t } from './texts.svelte';
	import type { State, Uptime } from './types';

	let { staking, now, uptime, plain = false }: { staking: State['staking']; now: number; uptime: Uptime | undefined; plain?: boolean } =
		$props();

	const RADIUS = 7;
	const DX = (RADIUS + 0.9) * Math.sqrt(3);
	const DY = (RADIUS + 0.9) * 1.5;

	const locale = $derived(settings.language);
	const seconds = $derived(staking.periodSeconds);
	const current = $derived(hourOf(now, staking));
	// Without an answer the empty lattice still shows what will be there
	const days = $derived(byDay(uptime?.hours ?? '-'.repeat(168), current, seconds));
	const names = $derived<Record<string, string>>({
		'1': t().week.seen,
		'0': t().week.missed,
		'-': t().week.before,
		'?': t().week.open
	});
	const share = (value: number | null) => (value === null ? '–' : formatPercent(value, locale));
	const clock = (start: number) =>
		new Date(start * 1000).toLocaleString(locale, { weekday: 'long', hour: '2-digit', minute: '2-digit' });
	/** Other rows are half a cell further, like in a honeycomb. */
	const x = (row: number, start: number) =>
		10 + new Date(start * 1000).getHours() * DX + (row % 2 ? DX / 2 : 0);
	const width = 24 * DX + DX / 2 + 4;
	const height = $derived(days.length * DY + 6);
</script>

<div>
	<h2>{t().week.title}</h2>
	{#if !uptime || !plain}
		<p class="muted">
			{uptime ? t().week.uptime(share(uptime.day), share(uptime.week), share(uptime.month)) : t().week.waiting}
		</p>
	{/if}
	<div class="lattice">
		<ol aria-hidden="true">
			{#each days as day (day[0].start)}
				<li>{new Date(day[0].start * 1000).toLocaleDateString(locale, { weekday: 'short' })}</li>
			{/each}
		</ol>
		<svg viewBox="0 0 {width} {height}" role="img" aria-label={t().week.title}>
			{#each days as day, row (day[0].start)}
				{#each day as { start, seen } (start)}
					<path d={hexagon(x(row, start), 10 + row * DY, RADIUS)} data-seen={seen}>
						<title>{clock(start)}: {names[seen] ?? seen}</title>
					</path>
				{/each}
			{/each}
		</svg>
	</div>
</div>

<style>
	p {
		margin-top: 4px;
	}

	.lattice {
		margin-top: 18px;
	}

	.lattice {
		display: flex;
		gap: 10px;
	}

	ol {
		display: flex;
		flex: none;
		flex-direction: column;
		font-size: 13px;
		color: var(--muted);
	}

	/* As high as the rows of the lattice, and never higher */
	li {
		display: flex;
		flex: 1 0 0;
		align-items: center;
		height: 0;
		line-height: 0;
	}

	@media (max-width: 600px) {
		li:nth-child(even) {
			visibility: hidden;
		}
	}

	svg {
		flex: 1;
		min-width: 0;
		overflow: visible;
	}

	path {
		fill: var(--cell);
	}

	[data-seen='1'] {
		fill: var(--block);
	}

	/* Not only another color, for people who cannot tell them apart */
	[data-seen='0'] {
		fill: none;
		stroke: var(--red);
		stroke-width: 1.8;
	}

	[data-seen='?'] {
		fill: none;
		stroke: var(--edge);
		stroke-width: 1.2;
	}
</style>
