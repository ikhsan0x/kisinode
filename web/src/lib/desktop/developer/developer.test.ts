import { afterEach, beforeEach, expect, mock, spyOn, test } from 'bun:test';
import { address, fakeNode, freshSettings, hexAddress } from '../../../../scripts/fake-node';
import { app } from '../../app.svelte';
import { kisiscan } from '../../kisiscan.svelte';
import { rpc } from '../../rpc';
import { Live } from './live.svelte';
import { MOST_FRAMES, follow, type Frame } from './trace';

const Socket = globalThis.WebSocket;

beforeEach(() => {
	freshSettings();
	fakeNode({ account: () => ({ token: null }) });
	kisiscan.ask = (async () => {}) as unknown as typeof kisiscan.ask;
});
afterEach(() => void (globalThis.WebSocket = Socket));

test('a transaction with thousands of calls is only followed for a while', async () => {
	const call = (calls: object[] = []) => ({ type: 'CALL', from: hexAddress('2'), to: hexAddress('3'), gasUsed: '0x1', input: '0x', calls });
	const inner = Array.from({ length: 50 }, () => call(Array.from({ length: 99 }, () => call())));
	const ask = spyOn(rpc, 'ask').mockResolvedValue(call(inner));
	const count = (frame: Frame): number => frame.calls.reduce((sum, one) => sum + 1 + count(one), 0);
	const left = (frame: Frame): number => frame.left + frame.calls.reduce((sum, one) => sum + left(one), 0);
	const frame = await follow('0x01');
	expect(count(frame)).toBe(MOST_FRAMES);
	expect(count(frame) + left(frame)).toBe(5_000);
	ask.mockRestore();
});

test('thousands of events at once are not all read', async () => {
	let socket: any;
	globalThis.WebSocket = class {
		constructor() {
			socket = this;
		}
		send() {}
		close() {}
	} as never;
	const call = app.call;
	const asked = mock(call);
	app.call = asked as never;
	const live = new Live('https://node.example');
	const log = (i: number) => ({ address: hexAddress('a'), topics: [], data: '0x', blockNumber: '0x5', logIndex: `0x${i.toString(16)}`, transactionHash: '0x01' });
	for (let i = 0; i < 5_000; i++) socket.onmessage({ data: JSON.stringify({ params: { subscription: '0x2', result: log(i) } }) });
	await Bun.sleep(50);
	expect(live.events).toHaveLength(50);
	expect(live.events[0]).toMatchObject({ index: 4_999, contract: address('a') });
	expect(asked.mock.calls.length).toBeLessThan(500);
	live.close();
});
