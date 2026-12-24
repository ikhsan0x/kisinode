<script lang="ts">
	import { onMount } from 'svelte';
	import { resolve } from '$app/paths';
	import {
		CASE_LABELS,
		readDeviceInfo,
		type BenchEvent,
		type BenchRequest,
		type Measurement
	} from '#lib/bench.ts';

	const BUDGET_MS = 2000;

	const formatter = new Intl.NumberFormat('id-ID', { maximumSignificantDigits: 3 });

	// The prerendered HTML shows up before the scripts do. Until they run, a tap
	// would be lost, so the button starts out disabled
	let status = $state<'loading' | 'idle' | 'running' | 'done' | 'error'>('loading');
	let progress = $state('');
	let results = $state<Measurement[]>([]);
	let report = $state('');
	let copyLabel = $state('Salin hasil');
	let worker: Worker | undefined;

	onMount(() => {
		status = 'idle';
		// Leaving the page must not keep a core busy
		return () => worker?.terminate();
	});

	function start() {
		worker?.terminate();
		status = 'running';
		progress = 'Menyiapkan…';
		results = [];
		copyLabel = 'Salin hasil';

		worker = new Worker(new URL('../../lib/bench.worker.ts', import.meta.url), {
			type: 'module'
		});
		worker.onerror = (event) => fail(event.message || 'Worker gagal dimuat');
		worker.onmessage = async ({ data }: MessageEvent<BenchEvent>) => {
			switch (data.type) {
				case 'running':
					progress = `Mengukur ${data.index + 1} dari ${data.total}…`;
					break;
				case 'result':
					results.push(data.measurement);
					break;
				case 'error':
					fail(data.message);
					break;
				case 'done':
					worker?.terminate();
					report = JSON.stringify(
						{ algorithm: 'ML-DSA-44', device: await readDeviceInfo(), results },
						null,
						2
					);
					progress = 'Selesai.';
					status = 'done';
			}
		};
		worker.postMessage({ budgetMs: BUDGET_MS } satisfies BenchRequest);
	}

	function fail(message: string) {
		worker?.terminate();
		progress = `Gagal: ${message}`;
		status = 'error';
	}

	async function copy() {
		try {
			await navigator.clipboard.writeText(report);
			copyLabel = 'Tersalin';
		} catch {
			// Clipboard access needs HTTPS. The text below can still be selected
			copyLabel = 'Tidak bisa menyalin, pilih teks di bawah';
		}
	}
</script>

<svelte:head>
	<title>Ukur ML-DSA-44 | Kisinode</title>
</svelte:head>

<main class="prose">
	<p><a href={resolve('/')}>Kisinode</a></p>
	<h1>Seberapa cepat perangkat ini?</h1>
	<p>
		Mengukur ML-DSA-44, tanda tangan post-quantum yang dipakai Kisinode. Butuh sekitar 15 detik.
		Agar hasilnya adil, matikan mode hemat baterai dan biarkan halaman ini terbuka.
	</p>
	<button class="button" onclick={start} disabled={status === 'loading' || status === 'running'}>
		{status === 'loading' ? 'Memuat…' : status === 'idle' ? 'Mulai' : 'Ulangi'}
	</button>
	<p role="status" class={{ error: status === 'error' }}>{progress}</p>

	{#if results.length}
		<table>
			<thead>
				<tr>
					<th scope="col">Operasi</th>
					<th scope="col">Median</th>
					<th scope="col">p95</th>
				</tr>
			</thead>
			<tbody>
				{#each results as result (result.case)}
					<tr>
						<th scope="row">{CASE_LABELS[result.case]}</th>
						<td>{formatter.format(result.median_ms)} ms</td>
						<td>{formatter.format(result.p95_ms)} ms</td>
					</tr>
				{/each}
			</tbody>
		</table>
	{/if}

	{#if status === 'done'}
		<p>
			Hasil hanya ada di halaman ini dan tidak dikirim ke mana pun. Salin lalu tempel ke
			<code>docs/BENCHMARK.md</code> atau ke percakapan Anda.
		</p>
		<button class="button" onclick={copy}>{copyLabel}</button>
		<pre>{report}</pre>
	{/if}
</main>

<style>
	table {
		width: 100%;
		border-collapse: collapse;
		font-variant-numeric: tabular-nums;
	}

	th,
	td {
		padding: 0.6rem 0.75rem 0.6rem 0;
		border-bottom: 1px solid var(--line);
		text-align: left;
		vertical-align: top;
	}

	th[scope='row'] {
		font-weight: 400;
	}

	thead th {
		color: var(--muted);
		font-size: 0.875rem;
	}

	td,
	thead th:not(:first-child) {
		padding-right: 0;
		padding-left: 0.75rem;
		text-align: right;
		white-space: nowrap;
	}

	pre {
		padding: 1rem;
		border: 1px solid var(--line);
		border-radius: 0.5rem;
		background: var(--panel);
		font-size: 0.8125rem;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}

	.error {
		color: #ff9d9d;
	}
</style>
