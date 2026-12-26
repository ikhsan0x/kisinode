/** Checks signatures of wallets without any cryptography here: the node asks the chain,
 * which knows the current key of every account. */
import { toBytes, toHex } from './encode';
import { addressOf, ready } from './keys';
import { RPC } from './network';
import { client } from './rpc';
import type { Hex } from './types';

/** Built-in functions of Kisinode, see docs/CONTRACTS.md and kips/kip-5.md. */
const SIGNATURE = '0x0000000000000000000000000000000000004b01';
const ACCOUNT_SIGNATURE = '0x0000000000000000000000000000000000004b02';
const SIGNATURE_LENGTH = 2_420;
const PUBLIC_KEY_LENGTH = 1_312;

/** `hash` is what the account has signed, such as the result of `hashTypedData` of viem. */
export async function verifyHash(
	{ address, hash, signature }: { address: Hex; hash: Hex; signature: Hex },
	rpc = RPC as string
): Promise<boolean> {
	const ask = client(rpc);
	const says = async (to: string, data: string) =>
		BigInt(await ask<Hex>('eth_call', { to, data }, 'latest')) === 1n;
	const bytes = toBytes(signature);
	if (toBytes(address).length !== 20 || toBytes(hash).length !== 32) return false;
	if (bytes.length === SIGNATURE_LENGTH) {
		const word = `0x${address.slice(2).padStart(64, '0')}`;
		return says(ACCOUNT_SIGNATURE, word + hash.slice(2) + signature.slice(2));
	}
	// The network does not know the key of a new account, so the wallet has added it
	if (bytes.length !== SIGNATURE_LENGTH + PUBLIC_KEY_LENGTH) return false;
	await ready();
	const owner = toHex(addressOf(bytes.slice(SIGNATURE_LENGTH)));
	if (owner !== address.toLowerCase()) return false;
	// Afterwards, the account could have another key
	const sent = await ask<Hex>('eth_getTransactionCount', address, 'latest');
	return BigInt(sent) === 0n && says(SIGNATURE, hash + signature.slice(2));
}

/** For `personal_sign`. Bytes can be given in hexadecimal. */
export async function verifyMessage(
	{ address, message, signature }: { address: Hex; message: string; signature: Hex },
	rpc = RPC as string
): Promise<boolean> {
	const text = new TextEncoder();
	const bytes = /^0x([0-9a-f]{2})*$/i.test(message) ? toBytes(message) : text.encode(message);
	const prefix = text.encode(`\x19Ethereum Signed Message:\n${bytes.length}`);
	const hash = await client(rpc)<Hex>('web3_sha3', toHex(new Uint8Array([...prefix, ...bytes])));
	return verifyHash({ address, hash, signature }, rpc);
}
