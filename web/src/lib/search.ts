import { app } from './app.svelte';
import { here } from './view';

/** The page of what somebody is looking for: a height, an id, or an address in any
 * format. `null` if this node knows nothing like that. */
export async function find(query: string): Promise<string | null> {
	// Upper and lower case only matter in addresses
	const text = query.trim();
	if (/^[\d.,]+$/.test(text)) {
		const height = Number(text.replace(/[.,]/g, ''));
		return (await app.call('block', height)) ? `${here('/block')}?n=${height}` : null;
	}
	if (/^(0x)?[0-9a-f]{64}$/i.test(text)) {
		const wanted = text.toLowerCase().slice(-64);
		if (await app.call('transaction', wanted)) return `${here('/transaction')}?id=${wanted}`;
		const all = await app.call('blocks', Number.MAX_SAFE_INTEGER, Number.MAX_SAFE_INTEGER);
		const block = all.find(({ id }) => id === wanted);
		return block ? `${here('/block')}?n=${block.height}` : null;
	}
	const account = await app.call('account', text).catch(() => undefined);
	return account ? `${here('/address')}?a=${account.address}` : null;
}
