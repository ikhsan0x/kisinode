import { beforeEach, describe, expect, spyOn, test } from 'bun:test';
import { address, fakeNode, freshSettings } from '../../scripts/fake-node';
import { app } from './app.svelte';
import { HiddenError, canHide, isOver, isWaiting, sendHidden } from './hidden';
import type { ValidatorStatus } from './node/types';
import { RpcError, rpc } from './rpc';
import { settings } from './settings.svelte';

const me = address('1');
const id = 'ab'.repeat(32);
const now = () => Math.floor(Date.now() / 1000);
let asked: unknown[][];
/** What the node says about private transactions. Throws if it does not know them. */
let known: (hash: string) => unknown;

beforeEach(() => {
	freshSettings();
	fakeNode();
	asked = [];
	known = (hash) => (hash === `0x${id}` ? { expires: `0x${(now() + 300).toString(16)}` } : null);
	spyOn(rpc, 'ask').mockImplementation(async (method: string, ...params: unknown[]) => {
		asked.push([method, ...params]);
		return (method === 'kisi_sendTransaction' ? `0x${id}` : known(params[0] as string)) as never;
	});
});

describe('a private transaction', () => {
	test('is sent with the wish, and remembered', async () => {
		expect(await sendHidden('0x1234', me)).toBe(id);
		expect(asked[1]).toEqual(['kisi_sendTransaction', '0x1234', { private: true }]);
		const [tx] = settings.stored.hidden;
		expect(tx).toMatchObject({ id, sender: me });
		expect(tx.until).toBeGreaterThan(now() + 290);
	});

	test('is offered unless a validator runs in this browser', () => {
		const calls = [{ to: address('2'), value: '1' }];
		const validator = (state: ValidatorStatus['state']) => ({ state }) as ValidatorStatus;
		rpc.url = undefined;
		expect(canHide(calls, null)).toBe(false);
		rpc.url = 'https://rpc.example';
		expect(canHide(calls, null)).toBe(true);
		// Registered once, or running on a server
		expect(canHide(calls, validator('off'))).toBe(true);
		expect(canHide(calls, validator('votes'))).toBe(false);
		expect(canHide(calls, validator('waits'))).toBe(false);
		expect(canHide([...calls, { input: '0x00' }], null)).toBe(false);
	});

	test('never leaves for a node that would tell everybody', async () => {
		known = () => {
			throw new RpcError(-32601, 'unknown method');
		};
		await expect(sendHidden('0x1234', me)).rejects.toBeInstanceOf(HiddenError);
		expect(asked.map(([method]) => method)).not.toContain('kisi_sendTransaction');
		expect(settings.stored.hidden).toEqual([]);
	});

	test('is not sent in public if the node refuses it', async () => {
		spyOn(rpc, 'ask').mockImplementation(async (method: string, ...params: unknown[]) => {
			asked.push([method, ...params]);
			if (method === 'kisi_sendTransaction') throw new RpcError(-32000, 'no validator');
			return null as never;
		});
		await expect(sendHidden('0x1234', me)).rejects.toThrow('no validator');
		expect(asked.filter(([method]) => method === 'kisi_sendTransaction')).toHaveLength(1);
	});

	test('keeps its number until it is in a block, or dropped for sure', async () => {
		const tx = { id, sender: me, until: now() + 300 };
		const not = async () => false;
		settings.stored.hidden = [tx];
		expect(await isWaiting(me, not)).toBe(true);
		expect(await isWaiting(me, async () => true)).toBe(false);
		expect(await isWaiting(address('2'), not)).toBe(false);
		// A validator may still decide on a block that it has started
		settings.stored.hidden = [{ ...tx, until: now() - 30 }];
		expect(await isWaiting(me, not)).toBe(true);
		settings.stored.hidden = [{ ...tx, until: now() - 61 }];
		expect(await isWaiting(me, not)).toBe(false);
		expect(isOver(settings.stored.hidden[0])).toBe(true);
	});

	test('holds back whatever would get the same number', async () => {
		const real = Object.getPrototypeOf(app);
		let height: number | null = null;
		const own = {
			address: me,
			ask: async (method: string) => (method === 'transaction' ? { height } : method),
			checkHidden: real.checkHidden
		};
		const call = (method: string) => real.call.call(own, method);
		settings.stored.hidden = [{ id, sender: me, until: now() + 300 }];
		for (const method of ['send', 'sendInSession', 'openSession', 'closeSession', 'stake', 'startValidator']) {
			await expect(call(method)).rejects.toThrow('private_waiting');
		}
		expect(await call('quote')).toBe('quote');
		height = 7;
		expect(await call('send')).toBe('send');
	});
});
