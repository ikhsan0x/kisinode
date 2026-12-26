import type { Abi, AbiFunction } from '#lib/abi.ts';
import type { Call } from '#lib/node/types.ts';

/** See MAX_STEPS in core/src/transaction.rs. */
export const MOST_CALLS = 16;

/** A call that waits for others, to be signed together with them. */
export interface Collected {
	/** Name of the contract. */
	contract: string;
	item: AbiFunction;
	/** What the user has typed. */
	texts: string[];
	call: Call;
	abi: Abi;
}

/** Stays while the user opens other contracts, because the usual case is to allow one
 * contract something, and then to use another one. */
class Batch {
	calls = $state.raw<Collected[]>([]);
	readonly isFull = $derived(this.calls.length >= MOST_CALLS);

	add(call: Collected): void {
		if (!this.isFull) this.calls = [...this.calls, call];
	}

	remove(call: Collected): void {
		this.calls = this.calls.filter((other) => other !== call);
	}

	clear(): void {
		this.calls = [];
	}
}

export const batch = new Batch();
