<script lang="ts">
	/** Processor and memory since the page was opened, both from 0 to 100%. */
	import { node } from './api.svelte';
	import { t } from './texts.svelte';

	const WIDTH = 600;
	const HEIGHT = 150;
	/** Shown even before there is that much, so that the lines do not jump. */
	const SPAN = 600;

	const end = $derived(node.history.at(-1)?.time ?? 0);
	const x = (time: number) => WIDTH - ((end - time) / SPAN) * WIDTH;
	const line = (of: 'cpu' | 'memory') =>
		node.history.map((sample, i) => `${i ? 'L' : 'M'}${x(sample.time).toFixed(1)} ${(HEIGHT * (1 - sample[of] / 100)).toFixed(1)}`).join('');
</script>

<figure>
	<div>
		<ol aria-hidden="true"><li>100%</li><li>50%</li><li>0%</li></ol>
		<svg viewBox="0 0 {WIDTH} {HEIGHT}" preserveAspectRatio="none" role="img" aria-label={t().server.now}>
			{#each [0, HEIGHT / 2, HEIGHT] as y (y)}<path class="grid" d="M0 {y}H{WIDTH}" />{/each}
			<path class="memory" d={line('memory')} />
			<path class="cpu" d={line('cpu')} />
		</svg>
	</div>
	<figcaption>
		<span><i class="cpu"></i>{t().server.cpu}</span>
		<span><i class="memory"></i>{t().server.memory}</span>
		<span class="muted">{t().server.history}</span>
	</figcaption>
</figure>

<style>
	figure {
		margin: 0;
	}

	div {
		display: flex;
		gap: 10px;
		height: 170px;
		padding: 8px 0;
	}

	ol {
		display: flex;
		flex-direction: column;
		justify-content: space-between;
		margin: -8px 0;
		color: var(--muted);
		font-size: 13px;
		text-align: right;
	}

	svg {
		flex: 1;
		min-width: 0;
		height: 100%;
		overflow: visible;
	}

	path {
		fill: none;
		stroke-width: 2;
		stroke-linejoin: round;
		vector-effect: non-scaling-stroke;
	}

	.grid {
		stroke: var(--line);
		stroke-width: 1;
	}

	path.cpu {
		stroke: var(--block);
	}

	path.memory {
		stroke: var(--mine);
	}

	figcaption {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 20px;
		font-size: 14px;
	}

	i {
		display: inline-block;
		width: 14px;
		height: 3px;
		margin-right: 8px;
		vertical-align: middle;
		background: var(--block);
	}

	i.memory {
		background: var(--mine);
	}
</style>
