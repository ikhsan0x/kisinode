/** Payments to many people with one signature: a batch for a few, and MultiSend of
 * kips/kip-13.md for more. */
import { decodeErrorResult, encodeFunctionData, erc20Abi, parseAbi, type Hex } from 'viem';
import { app } from './app.svelte';
import { fromUnits, nameOf, toUnits } from './format';
import { explain, t } from './i18n/index.svelte';
import type { Call, Quote, Status, TokenBalance } from './node/types';
import { MULTI_SEND } from './system';

/** See `MAX_STEPS` in core/src/transaction.rs. */
const MOST_IN_BATCH = 16;
/** Surely fits into a transaction and a block if the receivers are known, see
 * `multisend_pays_hundreds_in_one_block_of_the_smallest_size` in core/tests/services.rs. */
const MOST_AT_ONCE = 300;
const MULTI_SEND_HEX = '0x4b49534900000000000000000000000000000002';
const ABI = parseAbi([
	'function disperseEther(address[] recipients, uint256[] values) payable',
	'function disperseToken(address token, address[] recipients, uint256[] values)',
	'error PaymentRefused(address recipient)'
]);

export interface Payment {
	address: string;
	hex: string;
	/** With a point, as in every amount. */
	amount: string;
	name?: string;
}

/** What is paid. KISI if it is missing. */
export type Asset = TokenBalance | undefined;

export const mostPayees = (status: Status | undefined): number =>
	status?.services ? MOST_AT_ONCE : status?.sessions ? MOST_IN_BATCH : 1;

export const unitsOf = (amount: string, asset: Asset): bigint => toUnits(amount, asset?.decimals);

export const sumOf = (payments: Payment[], asset?: Asset): bigint =>
	payments.reduce((sum, { amount }) => sum + unitsOf(amount, asset), 0n);

const transferData = (hex: string, units: bigint) =>
	encodeFunctionData({ abi: erc20Abi, functionName: 'transfer', args: [hex as Hex, units] });

/** The calls of one transaction that pays all of them. */
export async function paymentCalls(payments: Payment[], asset: Asset): Promise<Call[]> {
	const recipients = payments.map(({ hex }) => hex as Hex);
	const values = payments.map(({ amount }) => unitsOf(amount, asset));
	const many = payments.length > MOST_IN_BATCH;
	if (!asset) {
		if (!many) return payments.map(({ address, amount }) => ({ to: address, value: amount }));
		const input = encodeFunctionData({ abi: ABI, functionName: 'disperseEther', args: [recipients, values] });
		return [{ to: MULTI_SEND, value: fromUnits(sumOf(payments)), input }];
	}
	const to = asset.address;
	if (!many) return payments.map((_, i) => ({ to, input: transferData(recipients[i], values[i]) }));
	const token = (await app.call('readAddress', to)).hex as Hex;
	// Exactly the sum, so that nothing is allowed afterwards
	const approve = encodeFunctionData({
		abi: erc20Abi,
		functionName: 'approve',
		args: [MULTI_SEND_HEX, sumOf(payments, asset)]
	});
	const disperse = encodeFunctionData({
		abi: ABI,
		functionName: 'disperseToken',
		args: [token, recipients, values]
	});
	return [{ to, input: approve }, { to: MULTI_SEND, input: disperse }];
}

const whom = ({ address, name }: Payment) => name ?? nameOf(address);

/** The first payment that fails on its own, found by trying each one for free. */
async function firstRefused(payments: Payment[], asset: TokenBalance): Promise<Payment | undefined> {
	for (const payment of payments) {
		const input = transferData(payment.hex, unitsOf(payment.amount, asset));
		if (!(await app.call('read', asset.address, input)).success) return payment;
	}
}

async function whyRefused({ answer }: Quote, payments: Payment[], asset: Asset): Promise<string> {
	const { send } = t();
	if (asset) {
		if (sumOf(payments, asset) > BigInt(asset.units)) return send.notEnoughToken(asset.symbol);
		const refused = await firstRefused(payments, asset);
		if (refused) return send.tokenFails(whom(refused));
	}
	try {
		const { args } = decodeErrorResult({ abi: ABI, data: `0x${answer.output}` });
		const refused = payments.find(({ hex }) => hex.toLowerCase() === String(args?.[0]).toLowerCase());
		if (refused) return send.refuses(whom(refused));
	} catch {
		// Out of gas says nothing at all
	}
	return payments.length > 1 ? send.tooBig : t().contracts.refusedSilently;
}

export interface Quoted {
	calls: Call[];
	fee?: string;
	session?: Quote['session'];
	failure?: string;
}

/** What these payments cost, or why they are not possible together. */
export async function quotePayments(payments: Payment[], asset: Asset): Promise<Quoted> {
	try {
		const calls = await paymentCalls(payments, asset);
		const quote = await app.call('quote', calls);
		if (!quote.answer.success) return { calls, failure: await whyRefused(quote, payments, asset) };
		// Blocks keep a quarter of their room for what they do by themselves, see KIP-10
		const room = ((app.status?.gasLimit ?? 0) * 3) / 4;
		if (payments.length > MOST_IN_BATCH && (quote.gasLimit ?? 0) > room) {
			return { calls, failure: t().send.tooBig };
		}
		return { calls, fee: quote.session?.fee ?? quote.fee, session: quote.session };
	} catch (error) {
		return { calls: [], failure: explain((error as Error).message) };
	}
}
