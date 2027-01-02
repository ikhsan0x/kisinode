import { beforeEach, expect, test } from 'bun:test';
import { KisinodeProvider } from './provider';
import type { Hex } from './types';

const account: Hex = `0x${'1'.repeat(40)}`;
const to: Hex = `0x${'2'.repeat(40)}`;
let asked: unknown[][];
let provider: KisinodeProvider;

beforeEach(() => {
	const stored = new Map([['kisinode-account', account as string]]);
	globalThis.localStorage = { getItem: (key: string) => stored.get(key) ?? null } as never;
	asked = [];
	provider = new KisinodeProvider();
	provider.askWallet = (async (...request: unknown[]) => (asked.push(request), '0x01')) as never;
});

test('the wallet hears whether a transaction should be private', async () => {
	for (const wish of [true, false, undefined, 'yes']) {
		const tx = { from: account, to, value: '0x1', private: wish };
		await provider.request({ method: 'eth_sendTransaction', params: [tx] });
		await provider.request({ method: 'wallet_sendCalls', params: [{ calls: [{ to }], private: wish }] });
	}
	expect(asked.map(([, params]) => (params as { private: boolean }).private)).toEqual([
		true, true, false, false, false, false, false, false
	]);
});
