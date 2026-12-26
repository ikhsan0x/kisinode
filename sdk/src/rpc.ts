import { ProviderError } from './types';

export type Ask = <T = any>(method: string, ...params: unknown[]) => Promise<T>;

let id = 0;

/** Asks a node. Fails with the code and the words of the node. */
export function client(url: string): Ask {
	return async (method, ...params) => {
		const response = await fetch(url, {
			method: 'POST',
			headers: { 'content-type': 'application/json' },
			body: JSON.stringify({ jsonrpc: '2.0', id: ++id, method, params })
		});
		const { result, error } = await response.json();
		if (error) throw new ProviderError(error.code, error.message, error.data);
		return result;
	};
}
