import { beforeEach, expect, test } from 'bun:test';
import { decodeFunctionData, erc20Abi, getAddress, parseAbi, type Hex } from 'viem';
import { address, fakeNode, freshSettings, hexAddress } from '../../scripts/fake-node';
import { app } from './app.svelte';
import { mostPayees, paymentCalls, quotePayments, sumOf, type Payment } from './many';
import type { Status, TokenBalance } from './node/types';
import { MULTI_SEND } from './system';

const ABI = parseAbi([
	'function disperseEther(address[] recipients, uint256[] values) payable',
	'function disperseToken(address token, address[] recipients, uint256[] values)'
]);
const token = { address: address('a'), symbol: 'KOPI', decimals: 2, units: '100000' } as TokenBalance;
const people = (count: number): Payment[] =>
	Array.from({ length: count }, (_, i) => {
		const digits = (i + 16).toString(16).padStart(40, '0');
		return { address: `kisi${digits}`, hex: `0x${digits}`, amount: `${i + 1}.5` };
	});

beforeEach(() => {
	freshSettings();
	fakeNode();
	app.status = { gasLimit: 60_000_000 } as Status;
});

test('a few people get one call each', async () => {
	const payments = people(16);
	const calls = await paymentCalls(payments, undefined);
	expect(calls).toEqual(payments.map(({ address, amount }) => ({ to: address, value: amount })));
	for (const [i, call] of (await paymentCalls(payments, token)).entries()) {
		expect(call.to).toBe(token.address);
		expect(call.value).toBeUndefined();
		const { functionName, args } = decodeFunctionData({ abi: erc20Abi, data: call.input as Hex });
		expect([functionName, ...args!]).toEqual(['transfer', getAddress(payments[i].hex), BigInt(i) * 100n + 150n]);
	}
});

test('many people get exactly what is sent along', async () => {
	const payments = people(17);
	const calls = await paymentCalls(payments, undefined);
	expect(calls).toHaveLength(1);
	// 1.5 + 2.5 + ... + 17.5
	expect(calls[0]).toMatchObject({ to: MULTI_SEND, value: '161.5' });
	const [who, values] = decodeFunctionData({ abi: ABI, data: calls[0].input as Hex }).args as [Hex[], bigint[]];
	expect(who).toEqual(payments.map(({ hex }) => getAddress(hex)));
	expect(values.reduce((sum, value) => sum + value)).toBe(sumOf(payments));
});

test('MultiSend may take no more tokens than are paid', async () => {
	const payments = people(20);
	const [approve, pay] = await paymentCalls(payments, token);
	const allowed = decodeFunctionData({ abi: erc20Abi, data: approve.input as Hex });
	expect(approve.to).toBe(token.address);
	expect(allowed.functionName).toBe('approve');
	expect(allowed.args).toEqual([getAddress('0x4b49534900000000000000000000000000000002'), 22_000n]);
	expect(pay).toMatchObject({ to: MULTI_SEND });
	const { args } = decodeFunctionData({ abi: ABI, data: pay.input as Hex });
	expect(String(args![0]).toLowerCase()).toBe(hexAddress('a'));
	expect((args![2] as bigint[]).reduce((sum, value) => sum + value)).toBe(22_000n);
});

test('what is refused has a reason and no price', async () => {
	const refused = { answer: { success: false, output: '' }, gasLimit: 1 };
	// Only the third one takes no tokens
	const third = people(3)[2];
	fakeNode({
		quote: () => refused,
		read: (_: string, input: string) => ({ success: !input.includes(third.hex.slice(2)) })
	});
	freshSettings({ contacts: [{ name: 'Dewi', address: third.address }] });
	const quoted = await quotePayments(people(3), token);
	expect(quoted.fee).toBeUndefined();
	expect(quoted.failure).toContain('Dewi');
	const poor = await quotePayments(people(3), { ...token, units: '1' });
	expect(poor.failure).toContain('KOPI');
});

test('what does not fit into a block is not offered', async () => {
	const quote = (gasLimit: number) => () => ({ answer: { success: true }, gasLimit, fee: '0.1' });
	fakeNode({ quote: quote(45_000_000) });
	expect(await quotePayments(people(17), undefined)).toMatchObject({ fee: '0.1' });
	fakeNode({ quote: quote(45_000_001) });
	expect((await quotePayments(people(17), undefined)).failure).toBeDefined();
});

test('how many fit depends on the network', () => {
	expect(mostPayees(undefined)).toBe(1);
	expect(mostPayees({ sessions: true } as Status)).toBe(16);
	expect(mostPayees({ sessions: true, services: true } as Status)).toBe(300);
});
