<script lang="ts">
	/** One bar for every hour. Missed ones are short and red, so that nobody needs the
	 * color to see them. */
	import { untrack } from 'svelte';
	import { app } from '#lib/app.svelte.ts';
	import { formatClock, formatDay } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { StakesView } from '#lib/node/types.ts';

	interface Props {
		/** See `Uptime`. */
		hours: string;
		/** How many of the last ones. */
		count: number;
		/** Tells when each hour began. */
		stakes?: StakesView | null;
	}

	let { hours, count, stakes }: Props = $props();

	const HEIGHTS: Record<string, number> = { '1': 10, '0': 4, '?': 10, '-': 1.5 };

	const shown = $derived([...hours.slice(-count)]);
	const missed = $derived(shown.filter((hour) => hour === '0').length);
	const nextPeriod = $derived(stakes?.nextPeriod);
	const seconds = $derived(stakes?.periodSeconds ?? 3_600);
	const bars = $derived.by(() => {
		const { hourSeen, hourMissed, hourBefore, hourOpen } = t().validator;
		const names: Record<string, string> = {
			'1': hourSeen,
			'0': hourMissed,
			'?': hourOpen,
			'-': hourBefore
		};
		// Every second would be far too often
		const now = untrack(() => app.now);
		const current = (nextPeriod ?? now) + Math.floor((now - (nextPeriod ?? now)) / seconds) * seconds;
		return shown.map((hour, i) => {
			const start = current - (shown.length - 1 - i) * seconds;
			const when = nextPeriod ? `${formatDay(start, now)}, ${formatClock(start)}: ` : '';
			return { hour, height: HEIGHTS[hour] ?? 1.5, title: when + (names[hour] ?? hour) };
		});
	});
</script>

<svg
	viewBox="0 0 {shown.length} 10"
	preserveAspectRatio="none"
	role="img"
	aria-label={t().validator.strip(shown.length, missed)}
>
	{#each bars as { hour, height, title }, i (i)}
		<g>
			<title>{title}</title>
			<rect class="area" x={i} width="1" height="10" />
			<rect data-hour={hour} x={i + 0.14} y={10 - height} width="0.72" {height} />
		</g>
	{/each}
</svg>

<style>
	svg {
		display: block;
		width: 100%;
		height: 100%;
	}

	/* Between and above the bars, so that the title is easy to hit */
	.area {
		fill: transparent;
	}

	[data-hour] {
		fill: var(--edge);
		opacity: 0.6;
	}

	[data-hour='1'] {
		fill: var(--bar);
		opacity: 1;
	}

	[data-hour='0'] {
		fill: var(--red);
		opacity: 1;
	}
</style>
