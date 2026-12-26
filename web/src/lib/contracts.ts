/** What all pages do with contracts. */
import { getContractAddress, type Abi, type Hex } from 'viem';
import { BadValue, encodeCall, explainRefusal, parseValues, readOutput, type AbiFunction, type Shown } from './abi';
import { app } from './app.svelte';
import { parseAmount, shortAddress } from './format';
import { explain, t } from './i18n/index.svelte';
import type { Call, Quote } from './node/types';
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

/** Those with a name, then the others that the user has created. */
export function ownContracts(): { address: string; name: string }[] {
	const saved = settings.stored.contracts.map(({ address, name }) => ({ address, name }));
	const known = new Set(saved.map(({ address }) => address));
	const created = app.history.filter(
		({ kind, to, failed }) => kind === 'create' && to && !failed && !known.has(to)
	);
	return [...saved, ...created.map(({ to }) => ({ address: to!, name: shortAddress(to!) }))];
}

/** Why `parseValues` or viem did not take what somebody has typed. */
export function explainValue(error: unknown): string {
	const { message } = error as Error;
	const unreadable = error instanceof BadValue || !/^[a-z_]+$/.test(message);
	return unreadable ? t().contracts.badValue : explain(message);
}

/** Turns what somebody has typed into a call. Like the next two, it fails with a text for
 * the user. */
export async function readCall(
	item: AbiFunction,
	texts: string[],
	amount: string
): Promise<{ input: string; value: string }> {
	let input: string;
	try {
		const values = await parseValues(item.inputs, texts);
		input = encodeCall(item, values);
	} catch (error) {
		throw new Error(explainValue(error));
	}
	const value = parseAmount(amount || '0');
	if (value === null) throw new Error(t().errors.bad_amount);
	return { input, value };
}

/** Asks a contract something, for free. */
export async function askContract(
	address: string,
	item: AbiFunction,
	input: string,
	abi: Abi
): Promise<Shown> {
	const answer = await app.call('read', address, input);
	if (!answer.success) throw new Error(await explainRefusal(answer, abi));
	return readOutput(item, answer.output);
}

/** Tries something out on this node, before it costs anything. */
export async function tryOut(calls: Call[], abi?: Abi): Promise<Quote> {
	const quote = await app.call('quote', calls).catch((error: Error) => {
		throw new Error(explain(error.message));
	});
	if (!quote.answer.success) throw new Error(await explainRefusal(quote.answer, abi));
	return quote;
}
