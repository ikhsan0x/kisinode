/** What the explorer KisiScan knows about contracts. Only names come from there: balances
 * and transactions always come from the node in this browser. */
import type { Abi } from 'viem';
import { SvelteMap } from 'svelte/reactivity';

const TIMEOUT_MS = 5_000;

class KisiScan {
	/** Such as `https://kisiscan.kevincode.space`. Missing on networks without one. */
	site = $state<string>();
	/** `null` if nobody has verified the contract. */
	private known = new SvelteMap<string, Abi | null>();
	private asked = new Map<string, Promise<Abi | undefined>>();

	/** The interface from the verified source code, if it is known by now. */
	abiOf(address: string): Abi | undefined {
		return this.known.get(address) ?? undefined;
	}

	/** Asks for it, once per contract. Never fails. */
	ask(address: string): Promise<Abi | undefined> {
		let answer = this.asked.get(address);
		if (!answer) {
			answer = this.load(address);
			this.asked.set(address, answer);
		}
		return answer;
	}

	private async load(address: string): Promise<Abi | undefined> {
		if (!this.site) return undefined;
		try {
			const query = new URLSearchParams({ module: 'contract', action: 'getabi', address });
			const response = await fetch(`${this.site}/api?${query}`, {
				signal: AbortSignal.timeout(TIMEOUT_MS),
				referrerPolicy: 'no-referrer',
				credentials: 'omit'
			});
			const { status, result } = (await response.json()) as { status: string; result: string };
			const abi = status === '1' ? (JSON.parse(result) as unknown) : null;
			this.known.set(address, Array.isArray(abi) ? (abi as Abi) : null);
		} catch {
			// Try again next time
			this.asked.delete(address);
		}
		return this.abiOf(address);
	}
}

export const kisiscan = new KisiScan();
