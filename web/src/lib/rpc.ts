/** Asks a node on the internet: for pages without a node of their own, and for what the one
 * in the browser cannot answer. */

/** An answer of the node, in its own words. */
export class RpcError extends Error {
	constructor(
		readonly code: number,
		message: string,
		readonly data?: string
	) {
		super(message);
	}
}

export const rpc = {
	url: undefined as string | undefined,

	async ask<T>(method: string, ...params: unknown[]): Promise<T> {
		if (!this.url) throw new RpcError(0, 'this network has no public node');
		const response = await fetch(this.url, {
			method: 'POST',
			headers: { 'content-type': 'application/json' },
			body: JSON.stringify({ jsonrpc: '2.0', id: 1, method, params }),
			signal: AbortSignal.timeout(20_000)
		});
		const { result, error } = await response.json();
		if (error) throw new RpcError(error.code, error.message, error.data);
		return result as T;
	}
};
