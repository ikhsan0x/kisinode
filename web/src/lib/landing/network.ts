/** What the landing page asks the real network. Reading needs no wallet and no node. */
import { decodeAbiParameters } from 'viem';

export const RPC = 'https://rpc.kevincode.space';
export const CHAIN_ID = 5474;
/** Unix time of slot 0, and the length of a slot in seconds. */
const START = 1798147217;
export const SLOT_SECONDS = 6;
/** An ERC-20 token on this network that was made with the button in the wallet. */
const TOKEN = '0xa96ef35dcb3ee3256b6c5d5d27a7f81e60a4b6cc';

export interface RecentBlock {
	height: number;
	/** Unix time in seconds. */
	time: number;
}

async function ask(calls: [method: string, params: unknown[]][]): Promise<unknown[]> {
	const body = calls.map(([method, params], id) => ({ jsonrpc: '2.0', id, method, params }));
	const response = await fetch(RPC, {
		method: 'POST',
		headers: { 'Content-Type': 'application/json' },
		body: JSON.stringify(body),
		signal: AbortSignal.timeout(10_000)
	});
	if (!response.ok) throw new Error('the network does not answer');
	const answers = (await response.json()) as { id: number; result?: unknown }[];
	return answers.sort((a, b) => a.id - b.id).map(({ result }) => result);
}

/** Reports the newest blocks, newest first, whenever there is a new one. `undefined`
 * if the network does not answer. Rests while nobody looks at the page. */
export function watchBlocks(
	count: number,
	report: (blocks: RecentBlock[] | undefined) => void
): () => void {
	let known: RecentBlock[] = [];
	let stopped = false;
	async function look() {
		if (document.hidden) return;
		try {
			const [newest] = await ask([['eth_blockNumber', []]]);
			const height = Number(newest);
			const from = Math.max(known[0]?.height ?? 0, height - count);
			if (height <= from) return;
			const heights = Array.from({ length: height - from }, (_, i) => height - i);
			const blocks = await ask(
				heights.map((n) => ['eth_getBlockByNumber', [`0x${n.toString(16)}`, false]])
			);
			const fresh = (blocks as { timestamp: string }[]).map(({ timestamp }, i) => ({
				height: heights[i],
				time: Number(timestamp)
			}));
			known = [...fresh, ...known].slice(0, count);
			if (!stopped) report(known);
		} catch {
			if (!stopped && known.length === 0) report(undefined);
		}
	}
	void look();
	const timer = setInterval(look, SLOT_SECONDS * 1000);
	return () => {
		stopped = true;
		clearInterval(timer);
	};
}

/** Milliseconds since the current slot has begun. */
export const slotAge = () => (Date.now() - START * 1000) % (SLOT_SECONDS * 1000);

export interface TokenFacts {
	name: string;
	symbol: string;
	/** In whole tokens. */
	supply: bigint;
}

export async function readToken(): Promise<TokenFacts> {
	// name(), symbol() and totalSupply()
	const calls = ['0x06fdde03', '0x95d89b41', '0x18160ddd'];
	const [name, symbol, supply] = (await ask(
		calls.map((data) => ['eth_call', [{ to: TOKEN, data }, 'latest']])
	)) as `0x${string}`[];
	const text = (data: `0x${string}`) => decodeAbiParameters([{ type: 'string' }], data)[0];
	return { name: text(name), symbol: text(symbol), supply: BigInt(supply) / 10n ** 18n };
}
