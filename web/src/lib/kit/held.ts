/** The token of the page of a token. */
import { app } from '../app.svelte';
import type { TokenBalance } from '../node/types';
import { madeToken } from './tokens';

/** One that the wallet holds, or one that it has none of but may still make more. `null`
 * for all others. */
export async function tokenOrMade(address: string): Promise<TokenBalance | null> {
	const held = (await app.call('tokens')).find((token) => token.address === address);
	if (held) return held;
	if (!(await madeToken(address).catch(() => null))) return null;
	const { token } = await app.call('account', address);
	return token && { ...token, units: '0' };
}
