import { decodeFunctionResult, encodeFunctionData, erc20Abi } from 'viem';
import { app } from './app.svelte';
import type { TokenView } from './node/types';
import { rpc } from './rpc';

/** How a token describes itself. `null` if it is not one. */
export async function tokenOf(address: string): Promise<TokenView | null> {
	// Without a node here, one on the internet has to do
	if (app.status) return (await app.call('account', address)).token;
	const { hex: to } = await app.call('readAddress', address);
	const read = async (functionName: 'name' | 'symbol' | 'decimals') => {
		const data = await rpc.ask<`0x${string}`>(
			'eth_call',
			{ to, data: encodeFunctionData({ abi: erc20Abi, functionName }) },
			'latest'
		);
		return decodeFunctionResult({ abi: erc20Abi, functionName, data });
	};
	try {
		const [name, symbol, decimals] = await Promise.all([read('name'), read('symbol'), read('decimals')]);
		return { address, name: String(name), symbol: String(symbol), decimals: Number(decimals) };
	} catch {
		return null;
	}
}
