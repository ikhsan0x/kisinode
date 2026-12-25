<script lang="ts">
	import Icon from '../ui/Icon.svelte';
	import { hexagon } from '../ui/hexagon';
	import { wantsCalm, whenSeen } from './motion.ts';
	import Replay from './Replay.svelte';
	import type { LandingTexts } from './texts.ts';

	/** A block goes from node to node, and each one checks it first. */
	let { texts }: { texts: LandingTexts } = $props();
	const icons = ['node', 'globe', 'globe'] as const;

	/** How often it was played. Nothing moves before the first time. */
	let run = $state(0);
</script>

<div {@attach whenSeen(() => (run ||= wantsCalm() ? 0 : 1), 0.5)}>
	{#key run}
		<ol class={{ play: run > 0 }}>
			{#each texts.how.places as [name, what], i (i)}
				{#if i > 0}
					<li class="link" aria-hidden="true" style:--at="{0.3 + (i - 1) * 2.1}s">
						<span class="track"><i></i></span>
					</li>
				{/if}
				<li class="place" style:--at="{i === 0 ? 0 : 1.2 + (i - 1) * 2.1}s">
					<svg viewBox="0 0 104 116" width="104" height="116" aria-hidden="true">
						<path class="ground" d={hexagon(52, 58, 52)} />
						<path class={['edge', i > 0 && 'check']} pathLength="1" d={hexagon(52, 58, 52)} />
						<g transform="translate(34 40) scale(1.5)">
							<Icon name={icons[i]} size={24} width={1.6} />
						</g>
					</svg>
					<span class={['mark', i > 0 && 'pop']}><Icon name="check" size={16} width={3.5} /></span>
					<b>{name}</b>
					<span class="what">{what}</span>
				</li>
			{/each}
		</ol>
	{/key}
	<Replay label={texts.again} onclick={() => run++} />
</div>

<style>
	ol {
		display: grid;
		grid-template-columns: auto 1fr auto 1fr auto;
		align-items: start;
	}

	.place {
		position: relative;
		display: grid;
		justify-items: center;
		width: 190px;
		text-align: center;
	}

	svg {
		overflow: visible;
		color: var(--text);
	}

	.ground {
		fill: var(--panel);
	}

	.edge {
		fill: none;
		stroke: var(--block);
		stroke-width: 4;
		stroke-linejoin: round;
		stroke-dasharray: 1 1;
	}

	.mark {
		position: absolute;
		top: 84px;
		left: calc(50% + 18px);
		display: grid;
		place-items: center;
		width: 32px;
		height: 32px;
		border-radius: 50%;
		background: var(--block);
		color: var(--ground);
		box-shadow: 0 0 0 4px var(--ground);
	}

	b {
		margin-top: 18px;
		font-size: 19px;
	}

	.what {
		color: var(--muted);
		text-wrap: balance;
	}

	.link {
		padding-top: 57px;
	}

	.track {
		position: relative;
		display: block;
		height: 3px;
		margin: 0 -30px;
		border-radius: 2px;
		background: var(--line);
	}

	/* As wide as the line, so that moving it by its own width takes the block along */
	i {
		position: absolute;
		inset: 0;
		opacity: 0;
	}

	i::after {
		content: '';
		position: absolute;
		top: -13px;
		left: -13px;
		width: 26px;
		height: 29px;
		background: var(--block);
		clip-path: polygon(50% 0, 100% 25%, 100% 75%, 50% 100%, 0 75%, 0 25%);
	}

	.play i {
		animation: go 0.95s cubic-bezier(0.5, 0, 0.3, 1) var(--at) both;
	}

	.play .check {
		animation: draw 0.8s linear var(--at) backwards;
	}

	.play .pop {
		animation: pop 0.35s cubic-bezier(0.2, 0.9, 0.3, 1.4) calc(var(--at) + 0.75s) backwards;
	}

	@keyframes go {
		0% {
			opacity: 0;
			transform: none;
		}
		15%,
		90% {
			opacity: 1;
		}
		100% {
			opacity: 0;
			transform: translateX(100%);
		}
	}

	@keyframes draw {
		from {
			stroke-dashoffset: 1;
		}
	}

	@keyframes pop {
		from {
			opacity: 0;
			transform: scale(0.4);
		}
	}

	@media (max-width: 760px) {
		ol {
			grid-template-columns: 104px 1fr;
			column-gap: 20px;
		}

		.place {
			grid-column: 1 / -1;
			grid-template-columns: subgrid;
			justify-items: start;
			align-content: center;
			width: auto;
			text-align: left;
		}

		.place svg {
			grid-row: 1 / 3;
		}

		.place b {
			align-self: end;
			margin: 0;
		}

		.mark {
			left: 70px;
		}

		.link {
			grid-column: 1;
			justify-self: center;
			padding: 0;
		}

		.track {
			width: 3px;
			height: 40px;
			margin: 0;
		}

		@keyframes go {
			0% {
				opacity: 0;
				transform: none;
			}
			15%,
			90% {
				opacity: 1;
			}
			100% {
				opacity: 0;
				transform: translateY(100%);
			}
		}
	}
</style>
