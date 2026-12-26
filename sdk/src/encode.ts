/** Transactions in the encoding of Kisinode (borsh), as in core/src/transaction.rs. */
import type { Call, Hex } from './types';

export function toBytes(hex: string): Uint8Array {
	const digits = hex.replace(/^0x/, '');
	if (digits.length % 2 || /[^0-9a-f]/i.test(digits)) throw new Error(`${hex} is not hexadecimal`);
	return Uint8Array.from(digits.match(/../g) ?? [], (pair) => parseInt(pair, 16));
}

export const toHex = (bytes: Uint8Array): Hex =>
	`0x${Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('')}`;

export const quantity = (value: bigint | number): Hex => `0x${value.toString(16)}`;

/** A number with its lowest byte first. */
function number(value: bigint, length: number): Uint8Array {
	if (value < 0n || value >> BigInt(8 * length)) throw new Error(`${value} does not fit`);
	return Uint8Array.from({ length }, (_, i) => Number((value >> BigInt(8 * i)) & 255n));
}

function address(hex: string): Uint8Array {
	const bytes = toBytes(hex);
	if (bytes.length !== 20) throw new Error(`${hex} is not an address`);
	return bytes;
}

function join(parts: Uint8Array[]): Uint8Array {
	const all = new Uint8Array(parts.reduce((sum, { length }) => sum + length, 0));
	let at = 0;
	for (const part of parts) {
		all.set(part, at);
		at += part.length;
	}
	return all;
}

function step({ to, value = 0n, data = '0x' }: Call): Uint8Array {
	const input = toBytes(data);
	return join([address(to), number(BigInt(value), 16), number(BigInt(input.length), 4), input]);
}

/** Everything that the sender signs. */
export interface Body {
	chainId: bigint;
	nonce: bigint;
	from: Hex;
	gas: bigint;
	maxFeePerGas: bigint;
	maxPriorityFeePerGas: bigint;
	calls: Call[];
}

const CALL = 0;
const BATCH = 4;

export function encodeBody(body: Body): Uint8Array {
	const { calls } = body;
	if (calls.length < 1 || calls.length > 16) throw new Error('a transaction has 1 to 16 calls');
	const action =
		calls.length === 1
			? [Uint8Array.of(CALL), step(calls[0])]
			: [Uint8Array.of(BATCH), number(BigInt(calls.length), 4), ...calls.map(step)];
	return join([
		number(body.chainId, 8),
		number(body.nonce, 8),
		address(body.from),
		number(body.gas, 8),
		number(body.maxFeePerGas, 16),
		number(body.maxPriorityFeePerGas, 16),
		...action
	]);
}

/** Values as text, because JSON does not know large numbers. */
export const plainCalls = (calls: Call[]) =>
	calls.map(({ to, value = 0n, data = '0x' }) => ({ to, value: quantity(BigInt(value)), data }));
