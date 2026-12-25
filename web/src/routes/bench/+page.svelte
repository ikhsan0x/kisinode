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
	import { t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';

	const BUDGET_MS = 2000;

	const formatter = $derived(
		new Intl.NumberFormat(settings.language, { maximumSignificantDigits: 3 })
	);

	// The prerendered HTML shows up before the scripts do. Until they run, a tap
	// would be lost, so the button starts out disabled
	let status = $state<'loading' | 'idle' | 'running' | 'done' | 'error'>('loading');
	let progress = $state('');
	let results = $state<Measurement[]>([]);
	let report = $state('');
	let copied = $state<boolean>();
	let worker: Worker | undefined;

	onMount(() => {
		status = 'idle';
		settings.applyTheme();
		// Leaving the page must not keep a core busy
		return () => worker?.terminate();
	});

	function start() {
		worker?.terminate();
		status = 'running';
		progress = t().bench.preparing;
		results = [];
		copied = undefined;

		worker = new Worker(new URL('../../lib/bench.worker.ts', import.meta.url), {
			type: 'module'
		});
		worker.onerror = (event) => fail(event.message || t().errors.unexpected);
		worker.onmessage = async ({ data }: MessageEvent<BenchEvent>) => {
			switch (data.type) {
				case 'running':
					progress = t().bench.measuring(data.index + 1, data.total);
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
					progress = t().bench.done;
					status = 'done';
			}
		};
		worker.postMessage({ budgetMs: BUDGET_MS } satisfies BenchRequest);
	}

	function fail(message: string) {
		worker?.terminate();
		progress = t().bench.failed(message);
		status = 'error';
	}

	async function copy() {
		try {
			await navigator.clipboard.writeText(report);
			copied = true;
		} catch {
			// Clipboard access needs HTTPS. The text below can still be selected
			copied = false;
		}
	}
</script>

<svelte:head>
	<title>{t().bench.title} | Kisinode</title>
</svelte:head>

<main class="prose">
	<p><a href={resolve('/')}>Kisinode</a></p>
	<h1>{t().bench.title}</h1>
	<p>
		{t().bench.text}
	</p>
	<button class="button" onclick={start} disabled={status === 'loading' || status === 'running'}>
		{status === 'loading'
			? t().common.loading
			: status === 'idle'
				? t().bench.start
				: t().bench.again}
	</button>
	<p role="status" class={{ error: status === 'error' }}>{progress}</p>

	{#if results.length}
		<table>
			<thead>
				<tr>
					<th scope="col">{t().bench.operation}</th>
					<th scope="col">{t().bench.median}</th>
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
			{t().bench.note}
		</p>
		<button class="button" onclick={copy}>
			{copied ? t().common.copied : copied === false ? t().bench.cannotCopy : t().bench.copy}
		</button>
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
		color: var(--red);
	}
</style>
