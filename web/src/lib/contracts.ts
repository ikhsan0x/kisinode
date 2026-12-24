import { getContractAddress, type Abi, type Hex } from 'viem';
import { app } from './app.svelte';
import { settings } from './settings.svelte';

/** Remembers a new contract. Its address follows from who created it and with
 * which transaction, so nobody has to wait for the block. */
export async function createdBy(id: string, name: string, abi: Abi): Promise<void> {
	const [tx, sender] = await Promise.all([
		app.call('transaction', id),
		app.call('readAddress', app.address)
	]);
	if (!tx) return;
	const from = sender.hex as Hex;
	const { address } = await app.call(
		'readAddress',
		getContractAddress({ from, nonce: BigInt(tx.nonce) })
	);
	settings.saveContract({ address, name, abi });
}
