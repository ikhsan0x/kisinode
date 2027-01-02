/** What other websites can ask this wallet for, in a window of its own. The other side is
 * in `sdk/src/popup.ts`, and the rules are in kips/kip-7.md. */
import { hashMessage, hexToString, isHex, type Hex } from 'viem';
import { app } from './app.svelte';
import { fromUnits, visible } from './format';
import { HiddenError, sendHidden } from './hidden';
import { compareFee } from './node/fee';
import type { Call, Key, Permissions, Prepared, Wish } from './node/types';
import { RpcError, rpc } from './rpc';
import { Refused, readTargets } from './sessionTargets';
import { settings } from './settings.svelte';
import { signedTypedData } from './typedData';

/** Codes of EIP-1193. */
export const REJECTED = 4001;
const UNAUTHORIZED = 4100;
const UNSUPPORTED = 4200;
const INVALID = -32602;
const TRY_AGAIN = -32000;

export class RequestError extends Error {
	constructor(
		readonly code: number,
		message: string
	) {
		super(message);
	}
}

export type Asked =
	| { kind: 'connect' }
	/** `hidden` tells whether only validators may see it before it is in a block. */
	| { kind: 'send'; calls: Call[]; hidden: boolean }
	| { kind: 'message'; text: string; hash: Hex }
	/** Only what is signed. `fields` are shown as they are. */
	| { kind: 'typed'; type: string; domain: Record<string, unknown>; contract?: string; fields: string; hash: Hex }
	| { kind: 'open'; number: number; root: string; permissions: Permissions }
	| { kind: 'close'; number: number };

/** Whether a website may ask at all. Without encryption, anybody in between could. */
export function isTrustworthy(origin: string): boolean {
	// Files on the disk and sandboxes have no origin
	if (!URL.canParse(origin)) return false;
	const { protocol, hostname } = new URL(origin);
	return protocol === 'https:' || (protocol === 'http:' && /^(localhost|127\.0\.0\.1)$/.test(hostname));
}

export const isConnected = (origin: string) =>
	settings.stored.sites.some((site) => site.origin === origin && site.address === app.address);

export function connect(origin: string): void {
	const others = settings.stored.sites.filter((site) => site.origin !== origin);
	const site = { origin, address: app.address, since: Math.floor(Date.now() / 1000) };
	settings.set({ sites: [site, ...others] });
}

const inKisi = (units: unknown) => fromUnits(BigInt((units as string | undefined) ?? 0));
const toKisi = async (address: string) => (await app.call('readAddress', address)).address;

/** Reads a request of a website. Fails with a `RequestError` for its developer. */
export async function read(origin: string, method: string, params: any): Promise<Asked> {
	if (method === 'connect') return { kind: 'connect' };
	const { hex } = await app.call('readAddress', app.address);
	if (!isConnected(origin) || String(params?.from).toLowerCase() !== hex.toLowerCase()) {
		throw new RequestError(UNAUTHORIZED, 'this account is not connected to this website');
	}
	try {
		switch (method) {
			case 'send': {
				const calls = (params.calls as any[]).map(async ({ to, value, data }) => ({
					to: await toKisi(to),
					value: inKisi(value),
					// In one spelling, since the names of functions are looked up by it
					input: data === undefined ? '0x' : isHex(data, { strict: true }) ? (data.toLowerCase() as Hex) : fail()
				}));
				return { kind: 'send', calls: await Promise.all(calls), hidden: params.private === true };
			}
			case 'signMessage': {
				// Anything else could look like one text and be hashed as another
				const raw: unknown = params.message;
				if (typeof raw !== 'string') return fail();
				const message = isHex(raw) ? { raw } : raw;
				return { kind: 'message', text: visible(readable(raw)), hash: hashMessage(message) };
			}
			case 'signTypedData': {
				const { type, domain, message, hash } = signedTypedData(JSON.parse(params.data));
				const { chainId, verifyingContract } = domain;
				// A permission for another chain would be of no use to anybody honest
				if (chainId !== undefined && Number(chainId) !== app.chainId) fail();
				return {
					kind: 'typed',
					type,
					domain,
					contract: verifyingContract === undefined ? undefined : await toKisi(String(verifyingContract)),
					fields: visible(JSON.stringify(message, null, 2)),
					hash
				};
			}
			case 'openSession': {
				const targets = await readTargets(params.targets, toKisi);
				return {
					kind: 'open',
					number: Number(params.number),
					root: String(params.root),
					permissions: {
						expires: Number(params.expires),
						limit: inKisi(params.limit),
						payments: params.payments === true,
						targets
					}
				};
			}
			case 'closeSession':
				return { kind: 'close', number: Number(params.number) };
		}
	} catch (error) {
		// It says already what is wrong
		if (error instanceof Refused) throw new RequestError(INVALID, error.message);
		console.error(error);
		throw new RequestError(INVALID, `the parameters of ${method} cannot be read`);
	}
	throw new RequestError(UNSUPPORTED, `${method} is not supported`);
}

function fail(): never {
	throw new Error('invalid');
}

function readable(message: string): string {
	if (!isHex(message)) return message;
	const text = hexToString(message);
	// Bytes that are no text would only look like nonsense
	return /[\0-\x08\x0e-\x1f\ufffd]/.test(text) ? message : text;
}

export function wishOf(asked: Asked): Wish | undefined {
	switch (asked.kind) {
		case 'send':
			return { calls: asked.calls };
		case 'open':
			return { open: { root: asked.root, permissions: asked.permissions } };
		case 'close':
			return { close: asked.number };
	}
}

/** Asks the network for the number and the price of a transaction. Fails with an
 * `RpcError` if a contract would refuse it. */
export async function prepare(wish: Wish): Promise<Prepared> {
	const { hex: from } = await app.call('readAddress', app.address);
	const action = await app.call('encodeWish', wish);
	const answer = await rpc.ask<Record<string, any>>('kisi_prepareTransaction', { from, action });
	// Or somebody could use the signature on that network
	if (Number(answer.chainId) !== app.chainId) {
		throw new RpcError(0, 'the node belongs to another network');
	}
	return {
		chainId: Number(answer.chainId),
		nonce: Number(answer.nonce),
		needsPublicKey: answer.needsPublicKey,
		gas: Number(answer.gas),
		maxFeePerGas: BigInt(answer.maxFeePerGas).toString(),
		maxPriorityFeePerGas: BigInt(answer.maxPriorityFeePerGas).toString()
	};
}

/** Most KISI that the network can take for it. */
export const highestFee = ({ gas, maxFeePerGas }: Prepared) =>
	fromUnits(BigInt(gas) * BigInt(maxFeePerGas));

/** Does what the user has agreed to. Resolves to the answer for the website. */
export async function carryOut(asked: Asked, origin: string, key: Key, prepared?: Prepared): Promise<unknown> {
	if (asked.kind === 'message' || asked.kind === 'typed') {
		const { hex } = await app.call('readAddress', app.address);
		// The network learns the key of an account from its first transaction
		const sent = await rpc.ask<Hex>('eth_getTransactionCount', hex, 'latest');
		return app.call('signHash', key, asked.hash, Number(sent) === 0);
	}
	const wish = wishOf(asked);
	if (!wish || !prepared) throw new Error('unexpected');
	if (asked.kind === 'open' && prepared.nonce !== asked.number) {
		throw new RequestError(TRY_AGAIN, 'another transaction came first, ask again');
	}
	try {
		await app.checkHidden();
	} catch {
		throw new RequestError(TRY_AGAIN, 'a private transaction of this account is still waiting');
	}
	const transaction = await app.call('signWish', key, prepared, wish);
	if (asked.kind === 'open') {
		await app.call('noteSession', asked.number, new URL(origin).host, asked.permissions.expires);
	}
	if (asked.kind === 'send' && asked.hidden) return sendPrivately(transaction);
	const hash = await rpc.ask<Hex>('kisi_sendTransaction', transaction);
	return asked.kind === 'open' ? { hash, number: asked.number } : hash;
}

/** What the network takes if its price stays the same. The highest price leaves room for twice
 * the base fee, and the tip comes on top of both. See `suggested_fee` in chain/src/transfer.rs. */
function likelyFee({ gas, maxFeePerGas, maxPriorityFeePerGas }: Prepared): string {
	return fromUnits((BigInt(gas) * (BigInt(maxFeePerGas) + BigInt(maxPriorityFeePerGas))) / 2n);
}

async function sendPrivately(transaction: string): Promise<Hex> {
	try {
		return `0x${await sendHidden(transaction, app.address)}`;
	} catch (error) {
		if (!(error instanceof HiddenError)) throw error;
		throw new RequestError(UNSUPPORTED, 'the node does not take private transactions. Nothing was sent');
	}
}

/** Signs these calls and only shows them to the validators. `shown` is the fee that the user
 * has seen. Resolves to the id of the transaction. */
export async function payPrivately(key: Key, calls: Call[], shown: string): Promise<string> {
	await app.checkHidden();
	const wish: Wish = { calls: calls.map((call) => ({ ...call, input: call.input ?? '0x' })) };
	const prepared = await prepare(wish);
	compareFee(likelyFee(prepared), shown);
	return sendHidden(await app.call('signWish', key, prepared, wish), app.address);
}
