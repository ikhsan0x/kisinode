<script lang="ts">
	import type { BenchCase, BenchEvent, BenchRequest } from '../bench';
	import { hexagon } from '../ui/hexagon';
	import { wantsCalm, whenSeen } from './motion.ts';
	import type { LandingTexts } from './texts.ts';

	/** The price of post-quantum signatures, and what this device makes of them. */
	let { texts, language }: { texts: LandingTexts; language: string } = $props();

	const CELL_BYTES = 64;
	const COLUMNS = 13;
	const R = 15;
	const place = (i: number) => {
		const row = Math.floor(i / COLUMNS);
		const x = R * Math.sqrt(3) * ((i % COLUMNS) + (row % 2) / 2 + 0.5);
		return { x, y: R + row * R * 1.5 };
	};
	const width = R * Math.sqrt(3) * (COLUMNS + 0.5);
	const rows = $derived(
		texts.quantum.sizes.map(([name, bytes], ours) => {
			const count = Math.round(bytes / CELL_BYTES);
			// They come faster and faster
			const delay = (i: number) => ours * 350 + 700 * (1 - (1 - i / count) ** 1.6);
			const cells = Array.from({ length: count }, (_, i) => ({ ...place(i), delay: delay(i) }));
			const height = R * 2 + (Math.ceil(count / COLUMNS) - 1) * R * 1.5;
			return { name, bytes, cells, height, ours: ours === 1 };
		})
	);

	let seen = $state(false);
	let phase = $state<'idle' | 'busy' | 'done' | 'failed'>('idle');
	let times = $state<Partial<Record<BenchCase, number>>>({});
	const number = $derived(new Intl.NumberFormat(language));
	const ms = $derived(new Intl.NumberFormat(language, { maximumSignificantDigits: 2 }));

	function measure() {
		phase = 'busy';
		const worker = new Worker(new URL('../bench.worker.ts', import.meta.url), { type: 'module' });
		const end = (next: 'done' | 'failed') => {
			worker.terminate();
			phase = next;
		};
		worker.onerror = () => end('failed');
		worker.onmessage = ({ data }: MessageEvent<BenchEvent>) => {
			if (data.type === 'result') times[data.measurement.case] = data.measurement.median_ms;
			if (data.type === 'error') end('failed');
			// The other measurements are for the speed test
			if (times.sign && times.verify_new_key) end('done');
		};
		worker.postMessage({ budgetMs: 700 } satisfies BenchRequest);
	}
</script>

<div class="sizes" {@attach whenSeen(() => (seen = !wantsCalm()), 0.35)}>
	{#each rows as { name, bytes, cells, height, ours } (name)}
		<div class="size">
			<p><b>{name}</b> <span class="numeric">{texts.quantum.bytes(number.format(bytes))}</span></p>
			<svg
				viewBox="0 0 {width} {height}"
				style:width="{(width / 520) * 100}%"
				class={{ play: seen }}
				aria-hidden="true"
			>
				{#each cells as { x, y, delay }, i (i)}
					<path d={hexagon(x, y, R - 1.6)} class={{ ours }} style:animation-delay="{delay}ms" />
				{/each}
			</svg>
		</div>
	{/each}
	<p class="small">{texts.quantum.scale}</p>
	<div class="measure">
		<button type="button" class="press" disabled={phase === 'busy'} onclick={measure}>
			{phase === 'busy' ? texts.quantum.busy : texts.quantum.measure}
		</button>
		<p role="status">
			{#if phase === 'done'}
				<b>{texts.quantum.result(ms.format(times.sign!), ms.format(times.verify_new_key!))}</b>
			{:else}
				{phase === 'failed' ? texts.quantum.failed : texts.quantum.note}
			{/if}
		</p>
	</div>
</div>

<style>
	.sizes {
		display: grid;
		gap: 26px;
	}

	p {
		display: flex;
		flex-wrap: wrap;
		gap: 0 12px;
	}

	.size b {
		font-weight: 600;
	}

	.size span,
	.small,
	.measure p {
		color: var(--muted);
	}

	svg {
		display: block;
		min-width: min(100%, 300px);
		margin-top: 10px;
	}

	path {
		fill: var(--edge);
	}

	.ours {
		fill: var(--mine);
	}

	.play path {
		transform-box: fill-box;
		transform-origin: center;
		animation: cell 0.45s cubic-bezier(0.2, 0.9, 0.3, 1.3) backwards;
	}

	.measure {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 10px 18px;
	}

	.measure p {
		flex: 1 1 220px;
	}

	.measure b {
		color: var(--text);
		font-weight: 600;
	}

	@keyframes cell {
		from {
			opacity: 0;
			transform: scale(0.2);
		}
	}
</style>
