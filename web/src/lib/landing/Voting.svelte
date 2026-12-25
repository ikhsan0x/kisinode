<script lang="ts">
	import { hexagon } from '../ui/hexagon';
	import { wantsCalm, whenSeen } from './motion.ts';
	import Replay from './Replay.svelte';
	import type { LandingTexts } from './texts.ts';

	/** Four validators, two rounds of votes, one final block. The last one is offline. */
	let { texts }: { texts: LandingTexts } = $props();

	const CENTER = [260, 190];
	const validators = [
		[84, 70],
		[436, 70],
		[84, 310],
		[436, 310]
	].map(([x, y], i) => ({ x, y, dx: CENTER[0] - x, dy: CENTER[1] - y, online: i < 3 }));
	const online = validators.filter((v) => v.online);
	/** Which quarter of the ring is on the side of each validator, clockwise from the top. */
	const SIDES = [3, 0, 2];
	/** A quarter of a ring around the block, for one vote. */
	const quarter = (i: number, r: number) => {
		const at = (turn: number) => {
			const angle = turn * 2 * Math.PI;
			return `${CENTER[0] + r * Math.sin(angle)} ${CENTER[1] - r * Math.cos(angle)}`;
		};
		return `M${at(i / 4 + 0.012)}A${r} ${r} 0 0 1 ${at((i + 1) / 4 - 0.012)}`;
	};

	let run = $state(0);
</script>

<div class="scene" {@attach whenSeen(() => (run ||= wantsCalm() ? 0 : 1), 0.45)}>
	{#key run}
		<div class={['pair', run > 0 && 'play']}>
			<svg viewBox="0 0 520 380" role="img" aria-label={texts.finality.scene}>
				{#each validators as { x, y, online }, i (i)}
					<path class={['way', !online && 'off']} d="M{x} {y}L{CENTER.join(' ')}" />
				{/each}
				{#each online as { x, y, dx, dy }, i (i)}
					{#each [1, 2] as round (round)}
						<path
							class={['vote', round === 2 && 'second']}
							d={hexagon(x, y, 11)}
							style:--dx="{dx}px"
							style:--dy="{dy}px"
							style:--at="{(round === 1 ? 1 : 2.4) + i * 0.16}s"
						/>
					{/each}
				{/each}
				<path class="under" d={hexagon(CENTER[0], CENTER[1], 62)} />
				<g class="block">
					<path d={hexagon(CENTER[0], CENTER[1], 52)} />
					<path class="tick" pathLength="1" d="M238 191l15 15 29-31" />
				</g>
				{#each { length: 4 }, i (i)}
					<path class="quarter" d={quarter(i, 76)} />
				{/each}
				{#each SIDES as side, i (i)}
					<path class="quarter one" d={quarter(side, 76)} style:--at="{1.55 + i * 0.16}s" />
					<path class="quarter two" d={quarter(side, 76)} style:--at="{2.95 + i * 0.16}s" />
				{/each}
				{#each validators as { x, y, online }, i (i)}
					<g class={['validator', !online && 'off']}>
						<path d={hexagon(x, y, 40)} />
						<text {x} y={y + 9}>{i + 1}</text>
					</g>
				{/each}
			</svg>
			<ol>
				{#each texts.finality.steps as step, i (i)}
					<li style:--at="{[0.2, 1, 3.4][i]}s"><b>{i + 1}</b> {step}</li>
				{/each}
			</ol>
		</div>
	{/key}
	<p>{texts.finality.offline}</p>
	<Replay label={texts.again} onclick={() => run++} />
</div>

<style>
	.pair {
		display: grid;
		grid-template-columns: minmax(0, 1.15fr) minmax(0, 1fr);
		gap: 32px 56px;
		align-items: center;
	}

	svg {
		display: block;
		width: 100%;
		overflow: visible;
	}

	.way {
		stroke: var(--line);
		stroke-width: 2.5;
	}

	.off {
		stroke-dasharray: 5 7;
	}

	.validator path {
		fill: var(--panel);
		stroke: var(--edge);
		stroke-width: 2.5;
		stroke-linejoin: round;
	}

	.validator text {
		fill: var(--text);
		font-size: 26px;
		font-weight: 600;
		text-anchor: middle;
	}

	.validator.off {
		opacity: 0.55;
	}

	.under {
		fill: var(--ground);
	}

	.block path:first-child {
		fill: var(--block);
	}

	.tick {
		fill: none;
		stroke: var(--ground);
		stroke-width: 9;
		stroke-linecap: round;
		stroke-linejoin: round;
		stroke-dasharray: 1 1;
	}

	.vote {
		fill: var(--mine);
		opacity: 0;
	}

	.vote.second {
		fill: var(--block);
	}

	.quarter {
		fill: none;
		stroke: var(--line);
		stroke-width: 8;
	}

	.quarter.one {
		stroke: var(--mine);
	}

	.quarter.two {
		stroke: var(--block);
	}

	ol {
		display: grid;
		gap: 18px;
		font-size: 19px;
	}

	li {
		display: flex;
		gap: 14px;
		align-items: center;
	}

	li b {
		display: grid;
		flex: none;
		place-items: center;
		width: 34px;
		height: 39px;
		background: var(--block);
		clip-path: polygon(50% 0, 100% 25%, 100% 75%, 50% 100%, 0 75%, 0 25%);
		color: var(--ground);
		font-size: 16px;
	}

	p {
		margin-top: 20px;
		color: var(--muted);
	}

	.play .vote {
		animation: travel 0.62s cubic-bezier(0.5, 0, 0.4, 1) var(--at) both;
	}

	.play .quarter.one,
	.play .quarter.two {
		animation: shown 0.25s ease-out var(--at) backwards;
	}

	.play .block {
		transform-box: fill-box;
		transform-origin: center;
		animation: propose 0.5s cubic-bezier(0.2, 0.9, 0.3, 1.2) 0.2s backwards;
	}

	/* Waits as an outline until enough votes are there */
	.play .block path:first-child {
		animation: decide 0.4s ease-out 3.4s backwards;
	}

	.play .tick {
		animation: draw 0.35s ease-out 3.65s backwards;
	}

	.play li {
		animation: step 0.5s ease-out var(--at) backwards;
	}

	@keyframes travel {
		0% {
			opacity: 0;
			transform: none;
		}
		20%,
		85% {
			opacity: 1;
		}
		100% {
			opacity: 0;
			transform: translate(var(--dx), var(--dy));
		}
	}

	@keyframes shown {
		from {
			opacity: 0;
		}
	}

	@keyframes propose {
		from {
			opacity: 0;
			transform: scale(0.5);
		}
	}

	@keyframes decide {
		from {
			fill: var(--cell);
		}
	}

	@keyframes draw {
		from {
			stroke-dashoffset: 1;
		}
	}

	@keyframes step {
		from {
			opacity: 0.35;
		}
	}

	@media (max-width: 760px) {
		.pair {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
