import { beforeEach, describe, expect, test } from 'bun:test';
import { decodeFunctionData, encodeEventTopics, encodeFunctionResult, type Hex } from 'viem';
import { address, fakeNode, freshSettings, hexAddress } from '../../scripts/fake-node';
import { app } from './app.svelte';
import { addContact, readAddress, readReceiver } from './contacts';
import { readList } from './desktop/payees';
import { changedNames, changedSince, ownNames, primaryName, readName, recordOf, rememberPaid } from './nameService';
import { NAMES_ABI, labelIn, wordOf } from './names';
import type { Status } from './node/types';
import { settings } from './settings.svelte';
import { KISI_NAMES } from './system';

const ZERO = hexAddress('0');
/** Where each name leads, by its label. */
let names: Record<string, string>;

beforeEach(() => {
	names = { budi: hexAddress('b') };
	freshSettings();
	app.status = { services: true } as Status;
	fakeNode({
		read: (_: string, data: Hex) => {
			const { functionName, args } = decodeFunctionData({ abi: NAMES_ABI, data });
			const target = names[labelIn(args![0] as Hex)] ?? ZERO;
			const results: Record<string, unknown> = {
				resolve: target,
				record: [target, 99n],
				nameOf: args![0] && String(args![0]).toLowerCase() === hexAddress('b') ? wordOf('budi') : `0x${'0'.repeat(64)}`
			};
			const output = encodeFunctionResult({ abi: NAMES_ABI, functionName, result: results[functionName] } as any);
			return { success: true, output: output.slice(2) };
		}
	});
});

describe('a name', () => {
	test('leads to its address', async () => {
		expect(await readName('Budi.kisi')).toEqual({ address: address('b'), hex: hexAddress('b'), name: 'budi.kisi' });
		expect(await recordOf('budi')).toMatchObject({ owner: address('b'), end: 99, target: address('b') });
		expect(await primaryName(address('b'))).toBe('budi.kisi');
		expect(await primaryName(address('c'))).toBeNull();
	});

	test('without an owner never leads to address zero', async () => {
		expect(readName('dewi.kisi')).rejects.toThrow('dewi.kisi');
		expect(await recordOf('dewi')).toMatchObject({ owner: null, target: null });
	});

	test('is not used before the network has names', () => {
		app.status = { services: false } as Status;
		expect(readName('budi.kisi')).rejects.toThrow();
	});

	test('is looked up again before something is signed', async () => {
		const payments = [{ address: address('c') }, { name: 'budi.kisi', address: address('b') }];
		expect(await changedSince(payments)).toBeNull();
		names.budi = hexAddress('c');
		expect(await changedSince(payments)).toContain('budi.kisi');
		delete names.budi;
		expect(await changedSince(payments)).toContain('budi.kisi');
	});

	test('that leads elsewhere than last time is noticed', () => {
		expect(changedNames([{ name: 'budi.kisi', address: address('b') }])).toEqual([]);
		rememberPaid([{ name: 'budi.kisi', address: address('b') }, { address: address('c') }]);
		expect(settings.stored.paidNames).toEqual({ 'budi.kisi': address('b') });
		expect(changedNames([{ name: 'budi.kisi', address: address('b') }])).toEqual([]);
		expect(changedNames([{ name: 'budi.kisi', address: address('c') }])).toEqual([
			{ name: 'budi.kisi', before: address('b'), address: address('c') }
		]);
	});
});

describe('own names', () => {
	const given = (from: string, name: Hex) => ({
		address: from,
		topics: encodeEventTopics({
			abi: NAMES_ABI,
			eventName: 'Transferred',
			args: { name, from: hexAddress('c'), to: hexAddress('b') }
		} as any).map((topic) => String(topic).slice(2)),
		data: ''
	});

	test('cannot be hidden by events of other contracts', async () => {
		names.dewi = hexAddress('b');
		app.address = address('b');
		app.history = [{ id: 'given', to: KISI_NAMES, steps: [] }] as any;
		const logs = [
			given(address('e'), `0x${'ff'.repeat(32)}`),
			given(address('e'), wordOf('dewi')),
			given(KISI_NAMES, wordOf('budi'))
		];
		const call = app.call;
		app.call = (async (method: string, ...args: unknown[]) =>
			method === 'transaction' ? { height: 1, logs } : call(method as any, ...(args as any))) as typeof app.call;
		expect((await ownNames()).map(({ label }) => label)).toEqual(['budi']);
	});
});

describe('a receiver', () => {
	test('can be an address, a link, a name or a contact', async () => {
		await addContact(' Dewi ', address('d'));
		expect((await readReceiver('dewi')).address).toBe(address('d'));
		for (const text of [address('d'), hexAddress('d'), `kisi:${address('d')}?amount=5`]) {
			expect((await readAddress(text)).address).toBe(address('d'));
		}
		expect((await readReceiver('budi.kisi')).address).toBe(address('b'));
		expect(readReceiver('nobody')).rejects.toThrow();
	});

	test('is in the address book only once', async () => {
		await addContact('Dewi', address('d'));
		expect(addContact('Dewi', address('e'))).rejects.toThrow();
		expect(addContact('Sari', hexAddress('d'))).rejects.toThrow();
		expect(settings.stored.contacts).toHaveLength(1);
	});
});

describe('a list of payments', () => {
	test('can have the forms of spreadsheets', async () => {
		await addContact('Dewi Lestari', address('d'));
		const list = ['Dewi Lestari, 25', '', `${address('c')}\t1.5`, `"budi.kisi";"2"`, `kisi:${address('e')}?amount=3`, 'Dewi Lestari 4 KISI'];
		const { payees, problems } = await readList(list.join('\r\n'));
		expect(problems).toEqual([]);
		expect(payees.map(({ address, amount }) => [address, amount])).toEqual([
			[address('d'), '25'],
			[address('c'), '1.5'],
			[address('b'), '2'],
			[address('e'), '3'],
			[address('d'), '4']
		]);
	});

	test('names every line that is wrong, and pays none of them', async () => {
		const list = ['nobody, 5', `${address('c')}, 0`, address('c'), `${address('c')}, 1,500`, `${address('c')}, 1`];
		const { payees, problems } = await readList(list.join('\n'));
		expect(problems.map(({ line }) => line)).toEqual([1, 2, 3, 4]);
		expect(payees).toHaveLength(1);
	});
});
