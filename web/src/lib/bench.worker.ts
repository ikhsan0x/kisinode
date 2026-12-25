import type { BenchEvent, BenchRequest, BlockTimes } from './bench';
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
			for (let index = 0; index < total - cases; index++) {
				send({ type: 'running', index: cases + index, total });
				const block = JSON.parse(blocks.run(index, GAS, data.budgetMs / 4)) as BlockTimes;
				block.disk_ms = await disk.write(block.state_entries, block.state_bytes);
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
	const opening = indexedDB.open(DATABASE, 1);
	opening.onupgradeneeded = () => opening.result.createObjectStore('entries');
	const database = await new Promise<IDBDatabase>((resolve, reject) => {
		opening.onsuccess = () => resolve(opening.result);
		opening.onerror = () => reject(opening.error);
	});
	let next = 0;
	return {
		/** Milliseconds until so many records are on the disk, in one transaction. */
		async write(entries: number, bytes: number): Promise<number> {
			const value = new Uint8Array(Math.max(1, Math.round(bytes / entries) - 32));
			const before = performance.now();
			const transaction = database.transaction('entries', 'readwrite', { durability: 'relaxed' });
			const store = transaction.objectStore('entries');
			for (let i = 0; i < entries; i++) {
				// Keys in no order, like the hashes of a real node
				const key = crypto.getRandomValues(new Uint8Array(32));
				new DataView(key.buffer).setUint32(28, next++);
				store.put(value, key);
			}
			await new Promise<void>((resolve, reject) => {
				transaction.oncomplete = () => resolve();
				transaction.onabort = () => reject(transaction.error);
			});
			return performance.now() - before;
		},
		close() {
			database.close();
			indexedDB.deleteDatabase(DATABASE);
		}
	};
}
