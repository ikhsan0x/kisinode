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

export interface BenchRequest {
	budgetMs: number;
}

export type BenchEvent =
	| { type: 'running'; index: number; total: number }
	| { type: 'result'; measurement: Measurement }
	| { type: 'done' }
	| { type: 'error'; message: string };

export const CASE_LABELS: Record<BenchCase, string> = {
	keygen: 'Buat kunci',
	sign: 'Tanda tangan',
	verify_new_key: 'Verifikasi, kunci baru',
	verify_cached_key: 'Verifikasi, kunci tersimpan',
	verify_block: 'Verifikasi 1 blok penuh (39 transaksi)',
	verify_certificate: 'Verifikasi bukti final (22 suara)'
};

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
