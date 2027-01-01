/** The token of the page of a token. */
import { app } from '../app.svelte';
import type { TokenBalance } from '../node/types';
import { madeToken } from './tokens';

/** One that the wallet holds, or one that it has none of but may still make more. `null`
 * for all others. */
export async function tokenOrMade(address: string): Promise<TokenBalance | null> {
	const token = await app.call('tokenBalance', address);
	if (!token || BigInt(token.units) > 0n) return token;
	return (await madeToken(address).catch(() => null)) && { ...token, units: '0' };
}
