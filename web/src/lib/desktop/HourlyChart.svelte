<script lang="ts" module>
	import { kisiscan } from '#lib/kisiscan.svelte.ts';
	import { scanned } from './scan.svelte.ts';

	const REFRESH_MS = 60_000;

	/** What the chart shows. Pages leave it out if this is `null`. */
	export const hourly = () => scanned(() => kisiscan.stats(), REFRESH_MS);
</script>

<script lang="ts">
	/** Transactions per hour of the whole network. */
	import { app } from '#lib/app.svelte.ts';
	import { formatInteger, formatUntil } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { ScanStats } from '#lib/kisiscan.svelte.ts';
	import Bars from '#lib/ui/Bars.svelte';
	import * as texts from './texts/explorer.ts';
	import { pick } from './texts/index.ts';

	interface Props {
		stats: ScanStats | undefined;
		flex?: string;
		/** Says that these numbers are not only from the blocks on this device. */
		scoped?: boolean;
	}

	let { stats, flex, scoped = false }: Props = $props();

	const text = $derived(pick(texts));
	const hours = $derived(stats?.hours ?? []);
	const total = $derived(formatInteger(hours.reduce((sum, count) => sum + count, 0)));
	const summary = $derived(!stats ? '' : scoped ? text.inNetwork(total) : text.inDay(total));
	const start = (index: number) => (stats?.hour ?? 0) - (hours.length - 1 - index) * 3600;
</script>

<Bars
	wide
	{flex}
	title={text.perHour}
	values={hours}
	name={(index) => formatUntil(start(index), app.now)}
	describe={t().explore.transactions}
	{summary}
	axis={[text.dayAgo, text.halfDayAgo, text.now]}
/>
