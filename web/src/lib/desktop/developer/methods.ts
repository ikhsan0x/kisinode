/** Methods of the RPC, with examples that work on every network. The lists are in
 * docs/CONTRACTS.md, docs/STAKING.md and kips/kip-8.md. Without those that only a wallet or
 * a WebSocket can use. */
import { encodeCall, functionsOf, isRead } from '#lib/abi.ts';
import { app } from '#lib/app.svelte.ts';
import { settings } from '#lib/settings.svelte.ts';

/** Things that exist on the chain, for the examples. Everything is hexadecimal. */
export interface Known {
	me: string;
	/** A contract, and a call that only reads. */
	contract: string;
	data: string;
	block: string;
	blockHash: string;
	/** Some blocks earlier. */
	since: string;
	transaction: string;
	/** The filter that was made last, if there is one. */
	filter?: string;
}

type Params = (known: Known) => unknown[];

const hex = (value: number) => `0x${value.toString(16)}`;
const TRACER = { tracer: 'callTracer' };
const none: Params = () => [];
const latest: Params = () => ['latest'];
const about: Params = ({ me }) => [me, 'latest'];
const call = ({ me, contract, data }: Known) => ({ from: me, to: contract, data });
const tried: Params = (known) => [call(known), 'latest'];
const filter: Params = (known) => [known.filter ?? '0x0'];

export const METHODS = {
	kisinode: {
		kisi_getRandomness: latest,
		kisi_getSessions: about,
		kisi_getRules: none,
		kisi_getValidators: none,
		kisi_getStaker: ({ me }) => [me],
		kisi_getBlock: latest,
		kisi_getCheckpoint: none,
		kisi_prepareTransaction: ({ me }) => [{ from: me, to: me, value: '0xde0b6b3a7640000' }]
	},
	chain: {
		eth_chainId: none,
		eth_blockNumber: none,
		eth_syncing: none,
		net_version: none,
		net_peerCount: none,
		web3_clientVersion: none
	},
	state: {
		eth_call: tried,
		eth_getBalance: about,
		eth_getTransactionCount: about,
		eth_getCode: ({ contract }) => [contract, 'latest'],
		eth_getStorageAt: ({ contract }) => [contract, '0x0', 'latest']
	},
	events: {
		eth_getLogs: ({ since }) => [{ fromBlock: since, toBlock: 'latest' }],
		eth_newFilter: ({ since }) => [{ fromBlock: since }],
		eth_newBlockFilter: none,
		eth_newPendingTransactionFilter: none,
		eth_getFilterChanges: filter,
		eth_getFilterLogs: filter,
		eth_uninstallFilter: filter
	},
	trying: {
		debug_traceTransaction: ({ transaction }) => [transaction, TRACER],
		debug_traceCall: (known) => [call(known), 'latest', TRACER],
		debug_traceBlockByNumber: ({ block }) => [block, TRACER],
		debug_traceBlockByHash: ({ blockHash }) => [blockHash, TRACER],
		eth_simulateV1: (known) => [{ blockStateCalls: [{ calls: [call(known)] }] }, 'latest'],
		eth_createAccessList: tried
	},
	transactions: {
		eth_getTransactionByHash: ({ transaction }) => [transaction],
		eth_getTransactionReceipt: ({ transaction }) => [transaction],
		eth_getTransactionBySenderAndNonce: ({ me }) => [me, '0x0'],
		eth_getTransactionByBlockNumberAndIndex: ({ block }) => [block, '0x0'],
		eth_getTransactionByBlockHashAndIndex: ({ blockHash }) => [blockHash, '0x0']
	},
	blocks: {
		eth_getBlockByNumber: () => ['latest', false],
		eth_getBlockByHash: ({ blockHash }) => [blockHash, false],
		eth_getBlockReceipts: latest,
		eth_getBlockTransactionCountByNumber: latest,
		eth_getBlockTransactionCountByHash: ({ blockHash }) => [blockHash]
	},
	fees: {
		eth_gasPrice: none,
		eth_maxPriorityFeePerGas: none,
		eth_feeHistory: () => ['0x5', 'latest', [50]],
		eth_estimateGas: (known) => [call(known)]
	},
	others: {
		web3_sha3: () => ['0x4b697369'],
		txpool_status: none
	}
} satisfies Record<string, Record<string, Params>>;

export type Group = keyof typeof METHODS;
const all: Record<string, Params> = Object.assign({}, ...Object.values(METHODS));

/** Wrapped KISI and its function `name()`. It is on every network. */
const WRAPPED = { contract: '0x4b49534900000000000000000000000000000001', data: '0x06fdde03' };

/** Collects what the examples need from the node in this browser. */
export async function lookAround(): Promise<Known> {
	const [me, [newest], transactions] = await Promise.all([
		app.call('readAddress', app.address),
		app.call('blocks', Number.MAX_SAFE_INTEGER, 1),
		app.call('transactions', undefined, 50)
	]);
	const height = newest?.height ?? 0;
	const recent = transactions.filter((tx) => tx.height !== null);
	const example = recent.find(({ kind }) => kind === 'call') ?? recent.at(0);
	return {
		me: me.hex,
		...(await ownContract()),
		block: hex(height),
		blockHash: `0x${newest?.id ?? ''.padStart(64, '0')}`,
		since: hex(Math.max(0, height - 100)),
		transaction: `0x${example?.id ?? ''.padStart(64, '0')}`
	};
}

/** Contracts of the user are more interesting than others. */
async function ownContract(): Promise<{ contract: string; data: string }> {
	for (const { address, abi } of settings.stored.contracts) {
		const item = functionsOf(abi).find((item) => isRead(item) && item.inputs.length === 0);
		if (!item) continue;
		const { hex, codeBytes } = await app.call('account', address);
		if (codeBytes !== null) return { contract: hex, data: encodeCall(item, []) };
	}
	return WRAPPED;
}

/** Whether a method asks about a filter, which has to exist. */
export const usesFilter = (method: string): boolean => all[method] === filter;

/** The request as somebody would write it. Short lists stay in one line. */
export function example(method: string, known: Known): string {
	const params = all[method](known);
	const lines = JSON.stringify(params, null, 2);
	const short = lines.replace(/\n */g, ' ').replace(/(?<=[[{]) | (?=[\]}])/g, '');
	const text = short.length <= 60 ? short : lines.replaceAll('\n', '\n  ');
	return `{\n  "method": "${method}",\n  "params": ${text}\n}`;
}

/** `null` if this is no request. */
export function readRequest(text: string): { method: string; params: unknown[] } | null {
	try {
		const { method, params = [] } = JSON.parse(text);
		return typeof method === 'string' && Array.isArray(params) ? { method, params } : null;
	} catch {
		return null;
	}
}

export function asCurl(url: string, { method, params }: { method: string; params: unknown[] }): string {
	const body = JSON.stringify({ jsonrpc: '2.0', id: 1, method, params });
	return `curl -s ${url} -H 'content-type: application/json' -d '${body.replaceAll("'", "'\\''")}'`;
}
