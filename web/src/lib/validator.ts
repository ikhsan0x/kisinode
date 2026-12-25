/** What the page does while this browser is a validator. */
import type { ValidatorStatus } from './node/types';

/** What the network keeps from every new validator, in KISI. See `REGISTRATION_FEE` in
 * core/src/staking/mod.rs. */
export const REGISTRATION_FEE = 10;

export const isRunning = (validator: ValidatorStatus | null | undefined): boolean =>
	!!validator && ['waits', 'votes', 'leaving'].includes(validator.state);

/** Keeps the screen on, because phones stop everything else with it. Returns what ends
 * that. */
export function keepAwake(): () => void {
	let lock: WakeLockSentinel | undefined;
	let over = false;
	const ask = async () => {
		if (document.visibilityState !== 'visible') return;
		// Refused if the battery is low
		const next = await navigator.wakeLock?.request('screen').catch(() => undefined);
		if (over) void next?.release();
		else lock = next;
	};
	// The browser takes it back whenever the page is hidden
	document.addEventListener('visibilitychange', ask);
	void ask();
	return () => {
		over = true;
		document.removeEventListener('visibilitychange', ask);
		void lock?.release();
	};
}

/** Seconds by which the clock of this device is ahead. Votes that come at the wrong time
 * do not count. `null` if nobody can tell. */
export async function clockError(): Promise<number | null> {
	try {
		const before = Date.now();
		const { headers } = await fetch('/network.json', { method: 'HEAD', cache: 'no-store' });
		const local = (before + Date.now()) / 2;
		const date = Date.parse(headers.get('date') ?? '');
		// The header has no fractions of a second
		return Number.isNaN(date) ? null : (local - date - 500) / 1_000;
	} catch {
		return null;
	}
}
