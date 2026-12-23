import type { BenchEvent, BenchRequest } from './bench';
import init, { benchCaseCount, runBenchCase } from './wasm/kisi';

const send = (event: BenchEvent) => postMessage(event);

// The benchmark blocks its thread, so it must not run on the main one
addEventListener('message', async ({ data }: MessageEvent<BenchRequest>) => {
	try {
		await init();
		const total = benchCaseCount();
		for (let index = 0; index < total; index++) {
			send({ type: 'running', index, total });
			send({ type: 'result', measurement: JSON.parse(runBenchCase(index, data.budgetMs)) });
		}
		send({ type: 'done' });
	} catch (error) {
		send({ type: 'error', message: error instanceof Error ? error.message : String(error) });
	}
});
