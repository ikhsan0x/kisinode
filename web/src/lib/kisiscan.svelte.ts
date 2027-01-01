/** What the explorer KisiScan knows. It has the whole history, while browsers forget old
 * blocks. Names of contracts and long statistics come from there. Balances, transactions
 * and everything that somebody signs always come from the node in this browser. */
import type { Abi } from 'viem';
import { SvelteMap } from 'svelte/reactivity';
import { isItem } from './abiItem';

const TIMEOUT_MS = 5_000;
const OPTIONS = (): RequestInit => ({
	signal: AbortSignal.timeout(TIMEOUT_MS),
	referrerPolicy: 'no-referrer',
	credentials: 'omit'
});

/** How reliable a validator is, see kips/kip-9.md. */
export interface Uptime {
	/** What it says it runs on. `browser` if it did not say which kind. */
	device: 'server' | 'desktop' | 'phone' | 'app' | 'browser';
	/** Unix time of its first and of its last check-in. */
	since: number;
	last: number;
	/** Share of the hours with a check-in, between 0 and 1. `null` if none is over yet. */
	day: number | null;
	week: number | null;
	month: number | null;
	/** One letter per hour, 168 of them, the oldest first: `1` checked in, `0` missed, `-`
	 * before the first check-in, `?` if the current hour can still get one. */
	hours: string;
}

/** Amounts are in the smallest unit, and addresses in the format of the network. */
export interface ScanStats {
	/** Of the whole history. */
	transactions: number;
	/** Per hour, for the last 24, the oldest first. The last one is not over yet. */
	hours: number[];
	/** Unix time at which the last of these hours began. */
	hour: number;
}

export interface ScanToken {
	address: string;
	name: string;
	symbol: string;
	decimals: number;
	supply: string;
	transfers: number;
	holders: number;
}

export interface ScanAccount {
	address: string;
	balance: string;
	nonce: number;
	contract: boolean;
}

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

	stats = () => this.get<ScanStats>('stats');

	/** The ones with the most holders first. */
	tokens = (page = 1) => this.get<ScanToken[]>(`tokens?page=${page}`);

	/** The richest first. */
	accounts = (page = 1) => this.get<{ total: number; accounts: ScanAccount[] }>(`accounts?page=${page}`);

	/** Names that it has seen go to an address. Only a hint: ask the own node about each. */
	namesOf = (owner: string) =>
		this.get<{ name: string }[]>(`names?owner=${encodeURIComponent(owner)}&limit=100`);

	/** By address. Without those who have never checked in. */
	async uptimes(): Promise<Map<string, Uptime> | null> {
		type Answer = { validators: { address: string; uptime: Uptime | null }[] } | null;
		const answer = await this.get<Answer>('validators');
		if (!answer) return null;
		return new Map(answer.validators.flatMap(({ address, uptime }) => (uptime ? [[address, uptime]] : [])));
	}

	/** `null` if this network has no explorer, or if it does not answer. Pages have to work
	 * without it. */
	private async get<T>(path: string): Promise<T | null> {
		if (!this.site) return null;
		try {
			const response = await fetch(`${this.site}/api/v1/${path}`, OPTIONS());
			return response.ok ? ((await response.json()) as T) : null;
		} catch {
			return null;
		}
	}

	private async load(address: string): Promise<Abi | undefined> {
		if (!this.site) return undefined;
		try {
			const query = new URLSearchParams({ module: 'contract', action: 'getabi', address });
			const response = await fetch(`${this.site}/api?${query}`, OPTIONS());
			const { status, result } = (await response.json()) as { status: string; result: string };
			const abi = status === '1' ? (JSON.parse(result) as unknown) : null;
			this.known.set(address, Array.isArray(abi) && abi.every(isItem) ? (abi as Abi) : null);
		} catch {
			// Try again next time
			this.asked.delete(address);
		}
		return this.abiOf(address);
	}
}

export const kisiscan = new KisiScan();
