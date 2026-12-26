import type { BenchEvent, BenchRequest, BlockTimes } from './bench';
import { putWrites, type Writes } from './node/storage';
import init, { BlockBench, benchCaseCount, runBenchCase } from './wasm/kisi';

/** Less than a full block, so that slow phones are done in a few minutes. The time grows
 * evenly with the gas. */
const GAS = 10_000_000;
const DATABASE = 'kisinode-bench';

const send = (event: BenchEvent) => postMessage(event);

// The benchmark blocks its thread, so it must not run on the main one
addEventListener('message', async ({ data }: MessageEvent<BenchRequest>) => {
	try {
		await init();
		const cases = benchCaseCount();
		const total = cases + BlockBench.count();
		for (let index = 0; index < cases; index++) {
			send({ type: 'running', index, total });
			send({ type: 'result', measurement: JSON.parse(runBenchCase(index, data.budgetMs)) });
		}
		const blocks = new BlockBench();
		const disk = await openDisk();
		try {
			// The chain of the setup, so that the database is not empty
			await disk.writeAll(blocks);
			for (let index = 0; index < total - cases; index++) {
				send({ type: 'running', index: cases + index, total });
				const block = JSON.parse(blocks.run(index, GAS, data.budgetMs / 4)) as BlockTimes;
				const rounds = await disk.writeAll(blocks);
				const times = rounds.map((round) => round.ms).sort((a, b) => a - b);
				block.disk_ms = times[times.length >> 1];
				block.disk_records = Math.max(...rounds.map((round) => round.records));
				block.disk_bytes = Math.max(...rounds.map((round) => round.bytes));
				send({ type: 'block', block });
			}
		} finally {
			disk.close();
		}
		send({ type: 'done' });
	} catch (error) {
		send({ type: 'error', message: error instanceof Error ? error.message : String(error) });
	}
});

/** A database of its own, which has nothing to do with the one of the node. */
async function openDisk() {
	// A run that was cut off may have left its data behind
	indexedDB.deleteDatabase(DATABASE);
	const opening = indexedDB.open(DATABASE, 1);
	opening.onupgradeneeded = () => opening.result.createObjectStore('chain');
	const database = await new Promise<IDBDatabase>((resolve, reject) => {
		opening.onsuccess = () => resolve(opening.result);
		opening.onerror = () => reject(opening.error);
	});
	return {
		/** Writes what the node would have written, each step in a transaction of its own,
		 * and says how long each one took. */
		async writeAll(blocks: BlockBench) {
			const rounds: { ms: number; records: number; bytes: number }[] = [];
			for (;;) {
				const before = performance.now();
				const taken = blocks.takeWrites() as [...Writes, packingMs: number] | undefined;
				if (!taken) return rounds;
				const [records, forgetBefore, packingMs] = taken;
				const transaction = database.transaction('chain', 'readwrite', { durability: 'relaxed' });
				putWrites(transaction.objectStore('chain'), [records, forgetBefore]);
				await new Promise<void>((resolve, reject) => {
					transaction.oncomplete = () => resolve();
					transaction.onabort = () => reject(transaction.error);
				});
				rounds.push({
					ms: performance.now() - before + packingMs,
					records: records.length,
					bytes: records.reduce((sum, [, value]) => sum + value.length, 0)
				});
			}
		},
		close() {
			database.close();
			indexedDB.deleteDatabase(DATABASE);
		}
	};
}
