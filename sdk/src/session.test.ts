import { afterEach, beforeEach, expect, mock, test } from 'bun:test';
import { Session } from './session';
import type { KisinodeProvider } from './provider';
import type { Hex } from './types';

const account: Hex = `0x${'1'.repeat(40)}`;
const contracts = [{ address: `0x${'2'.repeat(40)}` as Hex, functions: ['0x01020304'] }];
const limits = { duration: 3600, limit: 10n ** 18n, contracts };
const call = { to: contracts[0].address, data: '0x01020304' as Hex };

/** Just enough of IndexedDB: everything happens at once, and the callbacks come later. */
function fakeStore() {
	const kept = new Map<string, unknown>();
	const later = (object: any, name: string, result?: unknown) => {
		object.result = structuredClone(result);
		queueMicrotask(() => object[name]?.());
		return object;
	};
	const store = {
		get: (key: string) => later({}, 'onsuccess', kept.get(key)),
		put: (value: any) => void kept.set(value.account, structuredClone(value)),
		delete: (key: string) => void kept.delete(key)
	};
	const transaction = () => {
		const own: any = { objectStore: () => store };
		setTimeout(() => own.oncomplete(), 1);
		return own;
	};
	return { open: () => later({}, 'onsuccess', undefined), database: { transaction, close() {} } };
}

let answers: Record<string, unknown>;
let sent: string[];
/** What the wallet does with the request of a session. */
let wallet: (request: Promise<unknown>) => Promise<unknown>;
const provider = {
	account,
	ask: async (method: string, ...params: unknown[]) => {
		if (method === 'kisi_sendTransaction') sent.push(params[0] as string);
		return answers[method];
	},
	askWallet: (_: string, request: Promise<unknown>) => wallet(request)
} as unknown as KisinodeProvider;

beforeEach(() => {
	const { open, database } = fakeStore();
	globalThis.indexedDB = {
		open: () => {
			const request: any = open();
			request.result = database;
			return request;
		}
	} as never;
	sent = [];
	wallet = async (request) => (await request, { hash: '0x01' });
	const prepared = { chainId: '0x1562', nonce: '0x6', gas: '0x30d40', maxFeePerGas: '0x77359400', maxPriorityFeePerGas: '0x0' };
	answers = {
		eth_getTransactionCount: '0x5',
		eth_getTransactionReceipt: { status: '0x1' },
		kisi_prepareTransaction: prepared,
		kisi_sendTransaction: '0x02'
	};
});
afterEach(() => mock.restore());

test('a session signs no fee that the website has not expected', async () => {
	const session = await Session.open(provider, limits);
	await session.send([call]);
	expect(sent).toHaveLength(1);
	// 200,000 gas, so this is a little more than 0.1 KISI
	const prepared = answers.kisi_prepareTransaction as object;
	answers.kisi_prepareTransaction = { ...prepared, nonce: '0x7', maxFeePerGas: '0x746a528801' };
	await expect(session.send([call])).rejects.toThrow('fee');
	const careful = await Session.open(provider, { ...limits, maxFee: 1n });
	answers.kisi_prepareTransaction = prepared;
	await expect(careful.send([call])).rejects.toThrow('fee');
	expect(sent).toHaveLength(1);
});

test('no key of a session signs twice, whatever another session with its number does', async () => {
	const first = await Session.open(provider, limits);
	await first.send([call]);
	let meanwhile: Promise<unknown> = Promise.resolve();
	wallet = async (request) => {
		await request;
		// The second one has taken the place of the first one, whose marks are not in it
		meanwhile = first.send([{ ...call, data: '0x0102030405' }]);
		await meanwhile.catch(() => {});
		throw new Error('refused');
	};
	await expect(Session.open(provider, limits)).rejects.toThrow('refused');
	await expect(meanwhile).rejects.toThrow('got lost');
	expect(sent).toHaveLength(1);
	// And the first one is back, with its marks
	await expect(first.send([{ ...call, data: '0x0102030405' }])).rejects.toThrow('got lost');
});
