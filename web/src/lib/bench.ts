/** Mirrors `Case` in bench/src/lib.rs. */
export type BenchCase =
	| 'keygen'
	| 'sign'
	| 'verify_new_key'
	| 'verify_cached_key'
	| 'verify_block'
	| 'verify_certificate';

/** Mirrors `Measurement` in bench/src/lib.rs. */
export interface Measurement {
	case: BenchCase;
	median_ms: number;
	p95_ms: number;
	batches: number;
	ops_per_batch: number;
}

/** Mirrors `BlockTimes` in bench/src/blocks.rs, and what the disk needs. */
export interface BlockTimes {
	work: string;
	gas: number;
	check_ms: number;
	check_median_ms: number;
	store_ms: number;
	state_bytes: number;
	state_entries: number;
	growth_bytes: number;
	result_bytes: number;
	rounds: number;
	/** Writing what the node writes after such a block into IndexedDB, the median of
	 * all rounds. */
	disk_ms: number;
	/** The most records and bytes that one round wrote. */
	disk_records: number;
	disk_bytes: number;
}

/** Mirrors `BLOCK_GAS` in bench/src/blocks.rs. */
export const BLOCK_GAS = 60_000_000;
/** Checking and storing a block must not take longer, or votes would come too late. */
export const LIMIT_MS = 2000;

/** Time for a full block of this kind. */
export function fullBlock({ work, gas, check_ms, store_ms, disk_ms }: BlockTimes): number {
	// Payments fill a block by their size, whatever their gas
	const isLarge = work === 'transfers' || work === 'session_payments';
	const scale = isLarge ? 1 : BLOCK_GAS / gas;
	return (check_ms + store_ms + disk_ms) * scale;
}

/** Gas in millions that this device could check within the limit, whatever it is used for. */
export function mostGas(blocks: BlockTimes[]): number {
	const slowest = Math.max(...blocks.map(fullBlock));
	return Math.floor((LIMIT_MS / slowest) * (BLOCK_GAS / 1e6));
}

export interface BenchRequest {
	budgetMs: number;
}

export type BenchEvent =
	| { type: 'running'; index: number; total: number }
	| { type: 'result'; measurement: Measurement }
	| { type: 'block'; block: BlockTimes }
	| { type: 'done' }
	| { type: 'error'; message: string };

export interface DeviceInfo {
	userAgent: string;
	model?: string;
	platform?: string;
	cores: number;
	memoryGb?: number;
}

interface UserAgentData {
	getHighEntropyValues(
		hints: string[]
	): Promise<{ model?: string; platform?: string; platformVersion?: string }>;
}

/** Reads what the browser reveals about the device. Nothing leaves the page. */
export async function readDeviceInfo(): Promise<DeviceInfo> {
	// Chromium-only fields, missing from the TypeScript DOM types
	const nav = navigator as Navigator & { userAgentData?: UserAgentData; deviceMemory?: number };
	const info: DeviceInfo = {
		userAgent: nav.userAgent,
		cores: nav.hardwareConcurrency,
		memoryGb: nav.deviceMemory
	};
	try {
		// Chromium replaces the model in the user agent string with "K"
		const hints = await nav.userAgentData?.getHighEntropyValues(['model', 'platformVersion']);
		info.model = hints?.model || undefined;
		info.platform =
			[hints?.platform, hints?.platformVersion].filter(Boolean).join(' ') || undefined;
	} catch {
		// The browser refused. The user agent string is enough
	}
	return info;
}
