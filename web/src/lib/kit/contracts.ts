/** The contracts of kips/kip-16.md to 18: their interfaces, and how this wallet reads them.
 * What decides about money always comes from the own node. Old events come from a server,
 * because browsers forget old blocks, so everything in them has to be checked. */
import {
	decodeErrorResult,
	decodeEventLog,
	decodeFunctionResult,
	encodeEventTopics,
	encodeFunctionData,
	type Abi,
	type Hex
} from 'viem';
import interfaces from '../../../../contracts/build/kit.json';
import { app } from '../app.svelte';
import { explain, t } from '../i18n/index.svelte';
import { rpc, RpcError } from '../rpc';

export const ABIS = interfaces as unknown as Record<
	'KisiFactory' | 'KisiToken' | 'KisiCollection' | 'SharedWallet' | 'SharedWalletFactory' | 'KisiProofs',
	Abi
>;

/** The code `0x…` of a call. */
export const encode = (abi: Abi, functionName: string, args: readonly unknown[] = []): Hex =>
	encodeFunctionData({ abi, functionName, args });

/** Asks the own node. Fails with the name of the error if the contract refuses. */
export async function read<T>(to: string, abi: Abi, functionName: string, args: readonly unknown[] = []): Promise<T> {
	const answer = await app.call('read', to, encode(abi, functionName, args));
	const data = `0x${answer.output}` as const;
	if (!answer.success) throw new Error(errorName(abi, data) ?? t().contracts.refusedSilently);
	// An address without this contract answers nothing
	if (data === '0x') throw new Error(t().errors.unexpected);
	return decodeFunctionResult({ abi, functionName, data }) as T;
}

/** Name of a custom error, such as `SoldOut`. */
export function errorName(abi: Abi, data: Hex): string | undefined {
	try {
		return decodeErrorResult({ abi, data }).errorName;
	} catch {
		return undefined;
	}
}

/** An address as contracts write it. Fails with a text for the user. */
export const hexOf = async (address: string): Promise<Hex> =>
	(
		await app.call('readAddress', address).catch((error: Error) => {
			throw new Error(explain(error.message));
		})
	).hex as Hex;

/** An address as people see it. */
export const written = async (hex: string): Promise<string> => (await app.call('readAddress', hex)).address;

export interface Seen<T> {
	args: T;
	/** Where it comes from. */
	address: Hex;
	/** Of the transaction. */
	id: Hex;
	height: number;
}

/** The most blocks that a node searches at once. */
const RANGE = 10_000;
/** Of the error if too much was asked for at once. */
const LIMIT_EXCEEDED = -32_005;

/** What has been read already. Blocks never change, so only the newest are missing. */
interface Memory {
	all: Seen<unknown>[];
	next: number;
	/** When it was read last, in milliseconds. */
	at: number;
	running?: Promise<void>;
}
const memories = new Map<string, Memory>();
/** Only for tests, where another network begins with each of them. */
export const forgetEvents = () => memories.clear();

/** Events of a contract that a server knows, the oldest first. `filter` names indexed
 * values, and without an address it can be any contract. They are only hints: a server could
 * leave some out, or make them up. Does not ask again if the last answer is younger than
 * `age` seconds. */
export async function events<T>(
	address: string | undefined,
	abi: Abi,
	eventName: string,
	filter: Record<string, unknown> = {},
	age = 0
): Promise<Seen<T>[]> {
	const topics = encodeEventTopics({ abi, eventName, args: filter } as never) as Topics;
	const key = JSON.stringify([rpc.url, address, topics]);
	const memory: Memory = memories.get(key) ?? { all: [], next: 0, at: 0 };
	memories.set(key, memory);
	if (!memory.at || Date.now() - memory.at >= age * 1000) {
		memory.running ??= readOn(memory, address, abi, topics).finally(() => (memory.running = undefined));
		await memory.running;
	}
	return [...memory.all] as Seen<T>[];
}

type Log = { address: Hex; topics: [Hex, ...Hex[]]; data: Hex; transactionHash: Hex; blockNumber: Hex };

type Topics = readonly (Hex | readonly Hex[] | null)[];

/** Whether it is what was asked for. Nobody but the server has checked that. */
function fits(log: Log, address: string | undefined, topics: Topics, from: number, to: number): boolean {
	const height = Number(log.blockNumber);
	if (!(height >= from && height <= to)) return false;
	if (address && log.address?.toLowerCase() !== address.toLowerCase()) return false;
	return topics.every((wanted, i) => {
		if (!wanted) return true;
		const found = log.topics[i]?.toLowerCase();
		return [wanted].flat().some((topic) => topic.toLowerCase() === found);
	});
}

async function readOn(memory: Memory, address: string | undefined, abi: Abi, topics: Topics): Promise<void> {
	const newest = Number(await rpc.ask<Hex>('eth_blockNumber'));
	let range = RANGE;
	while (memory.next <= newest) {
		const to = Math.min(memory.next + range - 1, newest);
		const logs = await logsBetween(memory.next, to, address, topics);
		if (!logs && to > memory.next) {
			// Strangers can fill any range with events, and it stays like that. So look at less
			range = Math.ceil((to - memory.next + 1) / 2);
			continue;
		}
		const found: Seen<unknown>[] = [];
		// One block that is too much for the server is left out. Events are only hints
		for (const log of logs ?? []) {
			try {
				if (!fits(log, address, topics, memory.next, to)) continue;
				const { args } = decodeEventLog({ abi, topics: log.topics, data: log.data });
				found.push({ args, address: log.address, id: log.transactionHash, height: Number(log.blockNumber) });
			} catch {
				// Not what it claims to be
			}
		}
		memory.all.push(...found);
		memory.next = to + 1;
		range = Math.min(range * 2, RANGE);
	}
	memory.at = Date.now();
}

/** `null` if there are too many for one answer. */
async function logsBetween(from: number, to: number, address: string | undefined, topics: unknown): Promise<Log[] | null> {
	const range = { fromBlock: `0x${from.toString(16)}`, toBlock: `0x${to.toString(16)}` };
	try {
		return await rpc.ask<Log[]>('eth_getLogs', { address, topics, ...range });
	} catch (error) {
		// The same code can mean that this visitor has asked too often
		const isTooMuch = error instanceof RpcError && error.code === LIMIT_EXCEEDED && error.message.includes('range');
		if (isTooMuch) return null;
		throw error;
	}
}

const times = new Map<number, number>();
/** When a block was made, in seconds, as far as the server knows. */
export async function timeOf(height: number): Promise<number> {
	const known = times.get(height);
	if (known !== undefined) return known;
	const block = await rpc.ask<{ timestamp: Hex }>('eth_getBlockByNumber', `0x${height.toString(16)}`, false);
	times.set(height, Number(block.timestamp));
	return Number(block.timestamp);
}

/** What a stranger has written, without characters that nobody sees or that turn the text
 * around, and not longer than an honest one. */
export function cleanText(text: string, most: number): string {
	const letters = [...text.replace(/[\p{C}\p{Zl}\p{Zp}]/gu, '').replace(/\s+/g, ' ').trim()];
	return letters.length > most ? `${letters.slice(0, most).join('')}…` : letters.join('');
}

/** Any number, so that the same person can make the same thing again. */
export const randomWord = (): Hex =>
	`0x${[...crypto.getRandomValues(new Uint8Array(32))].map((byte) => byte.toString(16).padStart(2, '0')).join('')}`;
