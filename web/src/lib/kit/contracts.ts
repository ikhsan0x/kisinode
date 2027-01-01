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
import { rpc } from '../rpc';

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
	/** Of the transaction. */
	id: Hex;
	height: number;
}

/** The most blocks that a node searches at once. */
const RANGE = 10_000;

/** Events of a contract that a server knows, the oldest first. `filter` names indexed
 * values. They are only hints: a server could leave some out, or make them up. */
export async function events<T>(
	address: string,
	abi: Abi,
	eventName: string,
	filter: Record<string, unknown> = {}
): Promise<Seen<T>[]> {
	const topics = encodeEventTopics({ abi, eventName, args: filter } as never);
	const newest = Number(await rpc.ask<Hex>('eth_blockNumber'));
	const all: Seen<T>[] = [];
	for (let from = 0; from <= newest; from += RANGE) {
		const range = { fromBlock: `0x${from.toString(16)}`, toBlock: `0x${Math.min(from + RANGE - 1, newest).toString(16)}` };
		type Log = { topics: [Hex, ...Hex[]]; data: Hex; transactionHash: Hex; blockNumber: Hex };
		for (const log of await rpc.ask<Log[]>('eth_getLogs', { address, topics, ...range })) {
			try {
				const { args } = decodeEventLog({ abi, topics: log.topics, data: log.data });
				all.push({ args: args as T, id: log.transactionHash, height: Number(log.blockNumber) });
			} catch {
				// Not what it claims to be
			}
		}
	}
	return all;
}

/** Any number, so that the same person can make the same thing again. */
export const randomWord = (): Hex =>
	`0x${[...crypto.getRandomValues(new Uint8Array(32))].map((byte) => byte.toString(16).padStart(2, '0')).join('')}`;
