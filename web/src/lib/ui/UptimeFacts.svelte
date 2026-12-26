<script lang="ts">
	/** Everything about how reliable a validator is. */
	import { app } from '#lib/app.svelte.ts';
	import { formatAgo, formatDay, formatUptime } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Uptime } from '#lib/kisiscan.svelte.ts';
	import type { StakesView } from '#lib/node/types.ts';
	import DeviceName from './DeviceName.svelte';
	import UptimeStrip from './UptimeStrip.svelte';

	interface Props {
		uptime: Uptime;
		/** Hours of the strip. */
		count: number;
		stakes?: StakesView | null;
	}

	let { uptime, count, stakes }: Props = $props();

	const text = $derived(t().validator);
	const { device, since, last, day, week, month, hours } = $derived(uptime);
	const missed = $derived([...hours].filter((hour) => hour === '0').length);
</script>

<div class="uptime numeric">
	<p class="small muted">
		<span title={text.uptimeNote}>{text.uptime}</span>
		<span>{text.hours(count)}</span>
	</p>
	<div class="strip"><UptimeStrip {hours} {count} {stakes} /></div>
	<dl>
		<div>
			<dt class="small muted">{text.day}</dt>
			<dd>{formatUptime(day)}</dd>
		</div>
		<div>
			<dt class="small muted">{text.week}</dt>
			<dd>{formatUptime(week)}</dd>
		</div>
		<div>
			<dt class="small muted">{text.month}</dt>
			<dd>{formatUptime(month)}</dd>
		</div>
		<div>
			<dt class="small muted">{text.missedHours}</dt>
			<dd>{text.hours(missed)}</dd>
		</div>
		<div>
			<dt class="small muted">{text.since}</dt>
			<dd>{formatDay(since, app.now)}</dd>
		</div>
		<div>
			<dt class="small muted">{text.checkIn}</dt>
			<dd>{formatAgo(last, app.now)}</dd>
		</div>
		<div class="device">
			<dt class="small muted">{text.runsOn}</dt>
			<dd><DeviceName {device} /></dd>
			<dd class="small muted note">{text.deviceNote}</dd>
		</div>
	</dl>
</div>

<style>
	p {
		display: flex;
		justify-content: space-between;
	}

	.strip {
		height: 26px;
		margin: 4px 0 10px;
	}

	dl {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(96px, 1fr));
		gap: 10px 16px;
	}

	dd {
		font-weight: 600;
	}

	.device {
		grid-column: 1 / -1;
	}

	.note {
		font-weight: 400;
	}
</style>
