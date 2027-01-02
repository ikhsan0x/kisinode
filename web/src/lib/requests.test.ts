import { beforeEach, describe, expect, mock, spyOn, test } from 'bun:test';
import { hashMessage } from 'viem';
import { address, fakeNode, freshSettings, hexAddress } from '../../scripts/fake-node';
import { app } from './app.svelte';
import type { Key, Permissions, Prepared } from './node/types';
import { carryOut, connect, highestFee, isConnected, isTrustworthy, payPrivately, prepare, read, wishOf, type Asked } from './requests';
import { RpcError, rpc } from './rpc';
import { settings } from './settings.svelte';

const SITE = 'https://game.example';
const from = hexAddress('1');
const key = {} as Key;
const prepared = { chainId: 5474, nonce: 7, gas: 21_000, maxFeePerGas: '3' } as Prepared;

beforeEach(() => {
	freshSettings();
	fakeNode();
	spyOn(console, 'error').mockImplementation(() => {});
	Object.defineProperty(app, 'chainId', { value: 5474, configurable: true });
	connect(SITE);
});

/** Code of the error that a website gets. */
const codeOf = (answer: Promise<unknown>) =>
	answer.then(
		() => undefined,
		(error) => error.code
	);

test('only encrypted websites and this computer may ask', () => {
	for (const origin of [SITE, 'http://localhost:5173', 'http://127.0.0.1']) expect(isTrustworthy(origin)).toBe(true);
	for (const origin of ['http://game.example', 'null', '', 'file://', 'http://localhost.game.example']) {
		expect(isTrustworthy(origin)).toBe(false);
	}
});

describe('a website', () => {
	test('that is not connected learns and gets nothing', async () => {
		const other = 'https://other.example';
		expect(await codeOf(read(other, 'send', { from, calls: [] }))).toBe(4100);
		expect(await read(other, 'connect', undefined)).toEqual({ kind: 'connect' });
	});

	test('has to name the account that it knows', async () => {
		expect(await codeOf(read(SITE, 'send', { from: hexAddress('2'), calls: [] }))).toBe(4100);
		expect(await codeOf(read(SITE, 'send', undefined))).toBe(4100);
		// Another wallet in the same browser
		app.address = address('2');
		expect(isConnected(SITE)).toBe(false);
	});

	test('is stored once, and can come back', () => {
		connect(SITE);
		expect(settings.stored.sites).toHaveLength(1);
		settings.removeSite(SITE);
		expect(isConnected(SITE)).toBe(false);
	});
});

describe('a request', () => {
	test('to send shows the exact amount in KISI', async () => {
		const calls = [{ to: hexAddress('2'), value: '0xde0b6b3a7640001' }, { to: hexAddress('3'), data: '0xabcd' }];
		expect(await read(SITE, 'send', { from, calls })).toEqual({
			kind: 'send',
			hidden: false,
			calls: [
				{ to: address('2'), value: '1.000000000000000001', input: '0x' },
				{ to: address('3'), value: '0', input: '0xabcd' }
			]
		});
	});

	test('is read in one spelling, in which functions are found', async () => {
		const calls = [{ to: hexAddress('2'), data: '0x095EA7B3ABcd' }];
		expect(await read(SITE, 'send', { from, calls })).toMatchObject({ calls: [{ input: '0x095ea7b3abcd' }] });
	});

	test('with nonsense is refused', async () => {
		for (const call of [{ to: 'x' }, { to: hexAddress('2'), data: 'abc' }, { to: hexAddress('2'), value: 'much' }]) {
			expect(await codeOf(read(SITE, 'send', { from, calls: [call] }))).toBe(-32602);
		}
		expect(await codeOf(read(SITE, 'send', { from }))).toBe(-32602);
		expect(await codeOf(read(SITE, 'exportWallet', { from }))).toBe(4200);
	});

	test('to sign a text shows what is signed', async () => {
		expect(await read(SITE, 'signMessage', { from, message: 'Hello' })).toEqual({
			kind: 'message',
			text: 'Hello',
			hash: hashMessage('Hello')
		});
		// The same as bytes
		expect(await read(SITE, 'signMessage', { from, message: '0x48656c6c6f' })).toMatchObject({
			text: 'Hello',
			hash: hashMessage('Hello')
		});
		expect(await read(SITE, 'signMessage', { from, message: '0x0001ff' })).toMatchObject({ text: '0x0001ff' });
		// What looks like a text on the screen, and is hashed as something else
		const both = { raw: '0x1234', toString: 'Hello' };
		for (const message of [both, { raw: '0x1234' }, ['Hello'], 5, null, undefined]) {
			expect(await codeOf(read(SITE, 'signMessage', { from, message }))).toBe(-32602);
		}
	});

	test('to sign data for another chain is refused', async () => {
		const data = (chainId: number) =>
			JSON.stringify({
				types: { EIP712Domain: [{ name: 'chainId', type: 'uint256' }], Note: [{ name: 'text', type: 'string' }] },
				primaryType: 'Note',
				domain: { chainId },
				message: { text: 'hi' }
			});
		expect(await read(SITE, 'signTypedData', { from, data: data(5474) })).toMatchObject({ kind: 'typed', type: 'Note' });
		expect(await codeOf(read(SITE, 'signTypedData', { from, data: data(1) }))).toBe(-32602);
	});

	test('for a session allows payments only if it says so', async () => {
		const params = { from, number: 7, root: '0x01', expires: 99, limit: '0xde0b6b3a7640000', targets: [] };
		const asked = (await read(SITE, 'openSession', params)) as Extract<Asked, { kind: 'open' }>;
		expect(asked.permissions).toEqual({ expires: 99, limit: '1', payments: false, targets: [] });
		const sure = (await read(SITE, 'openSession', { ...params, payments: 'yes' })) as typeof asked;
		expect(sure.permissions.payments).toBe(false);
	});
});

describe('what was agreed to', () => {
	const permissions = { expires: 99, limit: '1', payments: false, targets: [] } as Permissions;

	test('is what gets signed', async () => {
		const calls = [{ to: address('2'), value: '1' }];
		const signWish = mock((..._: unknown[]) => '0xsigned');
		fakeNode({ signWish });
		const ask = spyOn(rpc, 'ask').mockResolvedValue('0xhash');
		expect(await carryOut({ kind: 'send', calls, hidden: false }, SITE, key, prepared)).toBe('0xhash');
		expect(signWish).toHaveBeenCalledWith(key, prepared, { calls });
		expect(ask).toHaveBeenCalledWith('kisi_sendTransaction', '0xsigned');
	});

	test('stays private if the user wants that', async () => {
		expect(await read(SITE, 'send', { from, calls: [], private: true })).toMatchObject({ hidden: true });
		expect(await read(SITE, 'send', { from, calls: [], private: 'yes' })).toMatchObject({ hidden: false });
		const calls = [{ to: address('2'), value: '1' }];
		fakeNode({ signWish: () => '0xsigned' });
		app.checkHidden = async () => {};
		const ask = spyOn(rpc, 'ask').mockClear().mockResolvedValue('0xab' as never);
		expect(await carryOut({ kind: 'send', calls, hidden: true }, SITE, key, prepared)).toBe('0xab');
		expect(ask).toHaveBeenCalledWith('kisi_sendTransaction', '0xsigned', { private: true });
		expect(ask).not.toHaveBeenCalledWith('kisi_sendTransaction', '0xsigned');
		// This node does not know private transactions
		ask.mockClear();
		ask.mockRejectedValue(new RpcError(-32601, 'unknown method') as never);
		expect(await codeOf(carryOut({ kind: 'send', calls, hidden: true }, SITE, key, prepared))).toBe(4200);
		expect(ask.mock.calls.map(([method]) => method)).not.toContain('kisi_sendTransaction');
	});

	test('does not take the number of a private transaction that waits', async () => {
		const signWish = mock(() => '0xsigned');
		fakeNode({ signWish });
		app.checkHidden = () => Promise.reject(new Error('private_waiting'));
		const calls = [{ to: address('2'), value: '1' }];
		expect(await codeOf(carryOut({ kind: 'send', calls, hidden: false }, SITE, key, prepared))).toBe(-32000);
		await expect(payPrivately(key, calls, '1')).rejects.toThrow('private_waiting');
		expect(signWish).not.toHaveBeenCalled();
		app.checkHidden = async () => {};
	});

	test('costs no more in private than the user has seen', async () => {
		const signWish = mock(() => '0xsigned');
		fakeNode({ signWish, encodeWish: () => '0x00' });
		const answer = { chainId: '0x1562', nonce: '0x7', gas: '0x5208', maxFeePerGas: '0x2386f26fc10000', maxPriorityFeePerGas: '0x0' };
		spyOn(rpc, 'ask').mockResolvedValue(answer as never);
		const calls = [{ to: address('2'), value: '1' }];
		await expect(payPrivately(key, calls, '60')).rejects.toThrow('fee_risen');
		expect(signWish).not.toHaveBeenCalled();
		// 21,000 gas at a base fee of half of it
		await payPrivately(key, calls, '105').catch(() => {});
		expect(signWish).toHaveBeenCalled();
	});

	test('opens no session under another number than the website knows', async () => {
		const signWish = mock(() => '0xsigned');
		fakeNode({ signWish, noteSession: () => {} });
		spyOn(rpc, 'ask').mockResolvedValue('0xhash');
		const open = { kind: 'open', number: 6, root: '0x01', permissions } as const;
		expect(await codeOf(carryOut(open, SITE, key, prepared))).toBe(-32000);
		expect(signWish).not.toHaveBeenCalled();
		expect(await carryOut({ ...open, number: 7 }, SITE, key, prepared)).toEqual({ hash: '0xhash', number: 7 });
	});

	test('is never prepared for the chain of somebody else', async () => {
		fakeNode({ encodeWish: () => '0x' });
		const answer = { chainId: '0x1562', nonce: '0x7', gas: '0x5208', maxFeePerGas: '0x3', maxPriorityFeePerGas: '0x1' };
		const ask = spyOn(rpc, 'ask').mockResolvedValue(answer);
		expect(await prepare({ calls: [] })).toMatchObject({ chainId: 5474, nonce: 7, gas: 21_000, maxFeePerGas: '3' });
		ask.mockResolvedValue({ ...answer, chainId: '0x1' });
		expect(prepare({ calls: [] })).rejects.toThrow('another network');
	});

	test('costs no more than was shown', () => {
		expect(highestFee(prepared)).toBe('0.000000000000063');
		expect(wishOf({ kind: 'close', number: 3 })).toEqual({ close: 3 });
		expect(wishOf({ kind: 'connect' })).toBeUndefined();
	});
});
