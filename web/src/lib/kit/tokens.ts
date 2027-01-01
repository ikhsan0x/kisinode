/** Tokens and collections from the factory, see kips/kip-16.md. */
import { toUnits } from '../format';
import { app } from '../app.svelte';
import type { Call } from '../node/types';
import { ABIS, cleanText, encode, events, hexOf, randomWord, read, written, type Seen } from './contracts';

const MAX_UNITS = 2n ** 256n - 1n;
/** What the contract accepts, in bytes. */
const LONGEST_NAME = 64;
const LONGEST_SYMBOL = 16;
/** Like the names of tokens, see chain/src/token.rs. */
const MOST_SHOWN_NAME = 40;
export const MOST_DECIMALS = 18;
/** Unique tokens in one transaction, and characters of a link. They surely fit, see
 * `a_class_fits_into_one_transaction` in core/tests/kit.rs. */
export const MOST_AT_ONCE = 20;
export const LONGEST_LINK = 100;

const bytes = (text: string) => new TextEncoder().encode(text).length;
export const isGoodName = (name: string) => name.trim() !== '' && bytes(name.trim()) <= LONGEST_NAME;
export const isGoodSymbol = (symbol: string) => symbol.trim() !== '' && bytes(symbol.trim()) <= LONGEST_SYMBOL;

export interface NewToken {
	name: string;
	symbol: string;
	decimals: number;
	/** In tokens, with a point. */
	supply: string;
	/** Who can make more. Missing if nobody can, ever. */
	owner?: string;
	/** The most tokens that there can be. Missing for no limit. */
	cap?: string;
}

export type Problem = 'name' | 'symbol' | 'decimals' | 'supply' | 'cap';

/** What is wrong with it, in the order of the form. */
export function problemsOf({ name, symbol, decimals, supply, owner, cap }: NewToken): Problem[] {
	const units = (amount: string): bigint | null => {
		try {
			const units = toUnits(amount, decimals);
			return units <= MAX_UNITS ? units : null;
		} catch {
			return null;
		}
	};
	const problems: Problem[] = [];
	if (!isGoodName(name)) problems.push('name');
	if (!isGoodSymbol(symbol)) problems.push('symbol');
	if (!Number.isInteger(decimals) || decimals < 0 || decimals > MOST_DECIMALS) return [...problems, 'decimals'];
	const [start, most] = [units(supply), cap === undefined ? MAX_UNITS : units(cap)];
	// A token that nobody has and nobody can make
	if (start === null || (start === 0n && !owner)) problems.push('supply');
	if (owner && (most === null || most === 0n || (start !== null && most < start))) problems.push('cap');
	return problems;
}

export interface Planned {
	call: Call;
	/** Where it will be, if the call succeeds. */
	address: string;
}

export async function planToken(token: NewToken): Promise<Planned> {
	const { tokens } = app.kit!;
	const { name, symbol, decimals, supply, owner, cap } = token;
	const config = {
		name: name.trim(),
		symbol: symbol.trim(),
		decimals,
		supply: toUnits(supply, decimals),
		cap: !owner ? 0n : cap === undefined ? MAX_UNITS : toUnits(cap, decimals),
		owner: owner ? await hexOf(owner) : `0x${'0'.repeat(40)}`
	};
	return plan(tokens, 'createToken', 'tokenAddress', config);
}

export interface NewCollection {
	name: string;
	symbol: string;
	/** Comes before every link, such as `ipfs://…/`. */
	baseUri: string;
	maxSupply: bigint;
	/** Who makes the tokens. */
	owner: string;
}

export async function planCollection({ name, symbol, baseUri, maxSupply, owner }: NewCollection): Promise<Planned> {
	const config = { name: name.trim(), symbol: symbol.trim(), baseUri: baseUri.trim(), maxSupply, owner: await hexOf(owner) };
	return plan(app.kit!.tokens, 'createCollection', 'collectionAddress', config);
}

async function plan(factory: string, create: string, predict: string, config: unknown): Promise<Planned> {
	const salt = randomWord();
	const address = await read<string>(factory, ABIS.KisiFactory, predict, [await hexOf(app.address), salt]);
	return {
		call: { to: await written(factory), input: encode(ABIS.KisiFactory, create, [config, salt]) },
		address: await written(address)
	};
}

/** Whether the factory has made this. Another contract could have the same code and hide
 * something. */
export const isFromFactory = async (address: string): Promise<boolean> =>
	!/^0x0{40}$/.test(await makerOf(address));

/** Who has made this with the factory, or zeros. */
const makerOf = async (address: string): Promise<string> =>
	app.kit ? read<string>(app.kit.tokens, ABIS.KisiFactory, 'creatorOf', [await hexOf(address)]) : `0x${'0'.repeat(40)}`;

export interface Receiver {
	hex: string;
	/** Empty if the number of the token is enough. */
	uri: string;
}

/** Makes one unique token for each of them, or none at all. */
export function mintCall(collection: string, receivers: Receiver[]): Call {
	const input =
		receivers.length === 1
			? encode(ABIS.KisiCollection, 'mint', [receivers[0].hex, receivers[0].uri])
			: encode(ABIS.KisiCollection, 'mintMany', [receivers.map(({ hex }) => hex), receivers.map(({ uri }) => uri)]);
	return { to: collection, input };
}

/** Fails if the receiver is a contract that cannot handle such a token. */
export const giveCall = (collection: string, from: string, to: string, id: bigint): Call => ({
	to: collection,
	// The one of both functions with this name that takes three values
	input: encode(ABIS.KisiCollection, 'safeTransferFrom', [from, to, id])
});

export interface Collection {
	address: string;
	name: string;
	symbol: string;
	/** Who can make more, or `null`. */
	owner: string | null;
	minted: bigint;
	maxSupply: bigint;
}

export const collectionName = async (address: string): Promise<string> =>
	cleanText(await read<string>(address, ABIS.KisiCollection, 'name'), MOST_SHOWN_NAME);

export async function collectionAt(address: string): Promise<Collection> {
	const ask = <T>(name: string) => read<T>(address, ABIS.KisiCollection, name);
	const [name, symbol, owner, minted, maxSupply] = await Promise.all([
		collectionName(address),
		ask<string>('symbol'),
		ask<string>('owner'),
		ask<bigint>('minted'),
		ask<bigint>('maxSupply')
	]);
	const short = cleanText(symbol, LONGEST_SYMBOL);
	return { address, name, symbol: short, owner: /^0x0{40}$/.test(owner) ? null : await written(owner), minted, maxSupply };
}

interface Created {
	creator: Hex;
	collection?: Hex;
	token?: Hex;
	name: string;
}
type Hex = `0x${string}`;

/** What this wallet has made with the factory, the newest first. */
export async function ownCreations(kind: 'token' | 'collection'): Promise<string[]> {
	if (!app.kit) return [];
	const event = kind === 'token' ? 'TokenCreated' : 'CollectionCreated';
	const creator = await hexOf(app.address);
	const seen: Seen<Created>[] = await events(app.kit.tokens, ABIS.KisiFactory, event, { creator });
	const found = await Promise.all(
		seen.reverse().map(async ({ args }) => {
			const address = await written((kind === 'token' ? args.token : args.collection)!);
			return (await makerOf(address)).toLowerCase() === creator.toLowerCase() ? [address] : [];
		})
	);
	return found.flat();
}

export interface MadeToken {
	/** May make more, or `null` if nobody ever can. */
	owner: string | null;
	/** Whether this wallet has made it with the factory. */
	mine: boolean;
	supply: bigint;
	cap: bigint;
}

/** What whoever has made a token with the factory, or may make more of it, can see and do.
 * `null` for everybody else, and for other tokens. */
export async function madeToken(address: string): Promise<MadeToken | null> {
	if (!app.kit) return null;
	const creator = await read<string>(app.kit.tokens, ABIS.KisiFactory, 'creatorOf', [await hexOf(address)]);
	if (/^0x0{40}$/.test(creator)) return null;
	const ask = <T>(name: string) => read<T>(address, ABIS.KisiToken, name);
	const [owner, supply, cap] = await Promise.all([ask<string>('owner'), ask<bigint>('totalSupply'), ask<bigint>('cap')]);
	const mine = creator.toLowerCase() === (await hexOf(app.address)).toLowerCase();
	const may = /^0x0{40}$/.test(owner) ? null : await written(owner);
	return mine || may === app.address ? { owner: may, mine, supply, cap } : null;
}

export const isNoLimit = (cap: bigint) => cap === MAX_UNITS;

export const mintMoreCall = async (token: string, to: string, units: bigint): Promise<Call> => ({
	to: token,
	input: encode(ABIS.KisiToken, 'mint', [await hexOf(to), units])
});

/** Nobody can make more afterwards. */
export const closeCall = (token: string): Call => ({ to: token, input: encode(ABIS.KisiToken, 'renounceOwnership') });
