<script lang="ts">
	import { hexagon } from '../ui/hexagon';
	import { wantsCalm } from './motion.ts';
	import { SLOT_SECONDS, slotAge, watchBlocks, type RecentBlock } from './network.ts';
	import type { LandingTexts } from './texts.ts';

	/** The logo as in section 19 of docs/PLAN.md: a hexagon that is split by the lines of
	 * its lattice. Around it, that lattice goes on with the newest blocks of the network. */
	let { texts, language }: { texts: LandingTexts; language: string } = $props();

	const CELL = 26;
	/** Cells around the logo, clockwise from the top, the inner ring first. */
	const cells = [3, 4].flatMap((ring) => {
		const found: { x: number; y: number; angle: number }[] = [];
		for (let q = -ring; q <= ring; q++) {
			for (let r = -ring; r <= ring; r++) {
				if (Math.max(Math.abs(q), Math.abs(r), Math.abs(q + r)) !== ring) continue;
				const [x, y] = [CELL * Math.sqrt(3) * (q + r / 2), CELL * 1.5 * r];
				found.push({ x, y, angle: (Math.atan2(x, -y) + 2 * Math.PI + 0.01) % (2 * Math.PI) });
			}
		}
		found.sort((a, b) => a.angle - b.angle);
		return found.map((cell, i) => ({ ...cell, ring, delay: (ring === 3 ? 950 : 1150) + i * 24 }));
	});

	let blocks = $state.raw<RecentBlock[]>();
	let quiet = $state(false);
	/** Goes up to play the opening again. */
	let run = $state(0);
	let now = $state(0);
	let age = $state<number>();

	$effect(() => {
		now = Date.now() / 1000;
		if (!wantsCalm()) age = slotAge();
		const clock = setInterval(() => (now = Date.now() / 1000), 10_000);
		const stop = watchBlocks(cells.length, (found) => {
			quiet = !found;
			blocks = found;
			now = Date.now() / 1000;
		});
		return () => {
			clearInterval(clock);
			stop();
		};
	});

	const number = $derived(new Intl.NumberFormat(language));
	const newest = $derived(blocks?.[0]);
	const ago = $derived.by(() => {
		const minutes = Math.max(0, Math.floor((now - (newest?.time ?? now)) / 60));
		if (minutes < 1) return texts.ago.now;
		return minutes < 60 ? texts.ago.minutes(minutes) : texts.ago.hours(Math.floor(minutes / 60));
	});
</script>

<figure>
	<div class="stage">
		<svg viewBox="-206 -186 412 372" aria-hidden="true">
			{#key run}
				{#each cells as { x, y, ring, delay }, i (i)}
					<g transform="translate({x} {y})">
						<g class="cell" style:animation-delay="{delay}ms">
							{#key blocks?.[i]?.height}
								<path
									d={hexagon(0, 0, CELL - 2)}
									class={{ outer: ring === 4, block: !!blocks?.[i], newest: i === 0 && !!blocks }}
								/>
							{/key}
							{#if blocks?.[i]}
								<text class={{ first: i === 0 }} y="4">{blocks[i].height}</text>
							{/if}
						</g>
					</g>
				{/each}
				<g transform="scale(0.32) translate(-256 -256)">
					<circle class="coin" cx="256" cy="256" r="256" />
					<g class="whole">
						<path class="white" d="M256 67.8 419 161.9V350.1L256 444.2 93 350.1V161.9z" />
						<path class="line" pathLength="1" d="M256 256V40" />
						<path class="line" pathLength="1" d="M256 256V472" />
						<path class="line" pathLength="1" d="M256 256 443 148" />
						<path class="line" pathLength="1" d="M256 256 443 364" />
					</g>
					<path
						class="white exact"
						d="M234 80.5 234 431.5 93 350.1 93 161.9ZM278 217.9 278 80.5 397 149.2ZM300 256 419 187.3 419 324.7ZM278 294.1 397 362.8 278 431.5Z"
					/>
				</g>
			{/key}
			<!-- A slot takes 6 seconds. The ring fills up until the next one -->
			{#if age !== undefined}
				<circle
					class="slot"
					r="89"
					pathLength="1"
					transform="rotate(-90)"
					style:animation-duration="{SLOT_SECONDS}s"
					style:animation-delay="-{age}ms"
				/>
			{/if}
		</svg>
		<button type="button" aria-label={texts.hero.logo} onclick={() => run++}></button>
	</div>
	<figcaption>
		<span>{texts.hero.blocks}</span>
		<b class="numeric" role="status">
			{#if newest}
				{texts.hero.newest(number.format(newest.height), ago)}
			{:else}
				{quiet ? texts.hero.quiet : '\u00a0'}
			{/if}
		</b>
	</figcaption>
</figure>

<style>
	figure {
		margin: 0;
	}

	.stage {
		position: relative;
	}

	svg {
		display: block;
		width: 100%;
		overflow: visible;
	}

	button {
		position: absolute;
		inset: 0;
		width: 40%;
		aspect-ratio: 1;
		margin: auto;
		border-radius: 50%;
	}

	.coin {
		fill: #6c5cff;
	}

	.white {
		fill: #fff;
		stroke: #fff;
		stroke-width: 10;
		stroke-linejoin: round;
	}

	.line {
		fill: none;
		stroke: #6c5cff;
		stroke-width: 34;
		stroke-dasharray: 1 1;
	}

	.whole {
		opacity: 0;
	}

	.cell path {
		fill: none;
		stroke: var(--line);
		stroke-width: 1.5;
	}

	.cell .block {
		fill: color-mix(in srgb, var(--block) 26%, var(--ground));
		stroke: none;
	}

	.cell .block.outer {
		fill: color-mix(in srgb, var(--block) 12%, var(--ground));
	}

	.cell .block.newest {
		fill: var(--block);
	}

	text {
		fill: var(--text);
		font-size: 11.5px;
		font-variant-numeric: tabular-nums;
		text-anchor: middle;
	}

	.first {
		fill: var(--ground);
		font-weight: 700;
	}

	.slot {
		fill: none;
		stroke: var(--block);
		stroke-width: 2.5;
		stroke-linecap: round;
		stroke-dasharray: 1 1;
		animation: fill linear infinite;
	}

	figcaption {
		display: grid;
		gap: 2px;
		margin-top: 14px;
		color: var(--muted);
		text-align: center;
	}

	b {
		color: var(--text);
		font-size: 18px;
		font-weight: 600;
	}

	@media (max-width: 560px) {
		text:not(.first) {
			display: none;
		}

		.first {
			font-size: 15px;
		}
	}

	@media (prefers-reduced-motion: no-preference) {
		.coin,
		.cell {
			transform-box: fill-box;
			transform-origin: center;
		}

		.coin {
			animation: grow 0.55s cubic-bezier(0.2, 0.9, 0.3, 1.15) backwards;
		}

		.whole {
			transform-origin: 256px 256px;
			animation:
				grow 0.5s cubic-bezier(0.2, 0.9, 0.3, 1) 0.2s backwards,
				/* The exact logo takes over once the lines are drawn */ shown 1.62s step-end;
		}

		.exact {
			animation: hidden 1.62s step-end;
		}

		.line {
			animation: fill 0.75s cubic-bezier(0.6, 0, 0.2, 1) 0.8s backwards;
		}

		/* The lines go on into the lattice */
		.cell {
			animation: cell 0.55s cubic-bezier(0.2, 0.9, 0.3, 1.2) backwards;
		}

		.newest {
			transform-box: fill-box;
			transform-origin: center;
			animation: arrive 0.7s cubic-bezier(0.2, 0.9, 0.3, 1.2);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.slot {
			display: none;
		}
	}

	@keyframes grow {
		from {
			opacity: 0;
			transform: scale(0.5);
		}
	}

	@keyframes shown {
		from,
		to {
			opacity: 1;
		}
	}

	@keyframes hidden {
		from,
		to {
			opacity: 0;
		}
	}

	@keyframes fill {
		from {
			stroke-dashoffset: 1;
		}
	}

	@keyframes cell {
		from {
			opacity: 0;
			transform: scale(0.4);
		}
	}

	@keyframes arrive {
		from {
			transform: scale(1.7);
			opacity: 0;
		}
	}
</style>
