<script lang="ts">
	import { wantsCalm, whenSeen } from './motion.ts';
	import type { LandingTexts } from './texts.ts';

	/** The schedule in `core/src/staking/emission.rs`: 101.5 million in the first year, 10%
	 * less every year, and in year 40 whatever is left of one billion. */
	let { texts, language }: { texts: LandingTexts; language: string } = $props();

	const YEARS = 40;
	const TOTAL = 1_000_000_000;
	const totals = [1_000_000];
	for (let year = 1; year < YEARS; year++) totals.push(totals[year - 1] + 101_500_000 * 0.9 ** (year - 1));
	totals.push(TOTAL);

	const [W, H] = [640, 300];
	const x = (year: number) => (year / YEARS) * W;
	const y = (total: number) => H - (total / TOTAL) * H;
	const line = totals.map((total, year) => `${x(year).toFixed(1)} ${y(total).toFixed(1)}`).join('L');

	let seen = $state(false);
	let year = $state(5);
	const number = $derived(new Intl.NumberFormat(language, { maximumFractionDigits: 0 }));
	const total = $derived(totals[year]);
	const daily = $derived((totals[year] - totals[year - 1]) / 365);
</script>

<div {@attach whenSeen(() => (seen = !wantsCalm()), 0.4)}>
	<div class="chart">
		<svg viewBox="0 0 {W} {H}" preserveAspectRatio="none" role="img" aria-label={texts.staking.chart}>
			{#each [0.25, 0.5, 0.75] as part (part)}<path class="grid" d="M0 {H * part}H{W}" />{/each}
			<g class={{ play: seen }}>
				<path class="area" d="M0 {H}L{line}L{W} {H}z" />
				<path class="curve" d="M{line}" />
			</g>
		</svg>
		<span class="marker" style:left="{(year / YEARS) * 100}%"></span>
		<span class="dot" style:left="{(year / YEARS) * 100}%" style:top="{(y(total) / H) * 100}%"></span>
	</div>
	<label>
		<span>{texts.staking.year} <b class="numeric">{year}</b></span>
		<input type="range" min="1" max={YEARS} bind:value={year} />
	</label>
	<dl>
		<div>
			<dt>{texts.staking.total(year)}</dt>
			<dd class="numeric">{number.format(total)}</dd>
		</div>
		<div>
			<dt>{texts.staking.daily}</dt>
			<dd class="numeric">{number.format(daily)}</dd>
		</div>
	</dl>
</div>

<style>
	.chart {
		position: relative;
		border-bottom: 2px solid var(--edge);
	}

	svg {
		display: block;
		width: 100%;
		height: clamp(200px, 26vw, 320px);
	}

	.grid {
		stroke: var(--line);
		vector-effect: non-scaling-stroke;
	}

	.area {
		fill: color-mix(in srgb, var(--mine) 22%, transparent);
	}

	.curve {
		fill: none;
		stroke: var(--mine);
		stroke-width: 4;
		vector-effect: non-scaling-stroke;
	}

	.play {
		animation: uncover 1.5s cubic-bezier(0.5, 0, 0.2, 1) backwards;
	}

	.marker {
		position: absolute;
		inset-block: 0;
		border-left: 2px dashed var(--edge);
	}

	.dot {
		position: absolute;
		width: 18px;
		height: 20px;
		margin: -10px 0 0 -8px;
		background: var(--text);
		clip-path: polygon(50% 0, 100% 25%, 100% 75%, 50% 100%, 0 75%, 0 25%);
	}

	label {
		display: grid;
		gap: 2px;
		margin-top: 12px;
	}

	input {
		width: 100%;
		height: 44px;
		margin: 0;
		accent-color: var(--mine);
		cursor: pointer;
	}

	dl {
		display: flex;
		flex-wrap: wrap;
		gap: 14px 48px;
		margin-top: 8px;
	}

	dt {
		color: var(--muted);
	}

	dd {
		font-size: clamp(24px, 2.6vw, 32px);
		font-weight: 700;
	}

	@keyframes uncover {
		from {
			clip-path: inset(0 100% 0 0);
		}
	}
</style>
