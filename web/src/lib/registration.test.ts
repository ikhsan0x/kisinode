import { beforeEach, describe, expect, test } from 'bun:test';
import { decodeFunctionData, encodeErrorResult, type Hex } from 'viem';
import { address, fakeNode, freshSettings } from '../../scripts/fake-node';
import { app } from './app.svelte';
import { t } from './i18n/index.svelte';
import { NAMES_ABI, commitmentOf, priceOf } from './names';
import type { Call, Key, Status } from './node/types';
import { costOf, newRegistration, register, registration, unfinished } from './registration.svelte';
import { settings } from './settings.svelte';
import { fromUnits } from './format';

const key = {} as Key;
const refusal = (errorName: string, args?: unknown[]) => ({
	answer: {
		success: false,
		output: encodeErrorResult({ abi: NAMES_ABI, errorName, args } as any).slice(2)
	}
});
const fine = { answer: { success: true, output: '' }, fee: '0.01' };

/** What was sent, by name of the function. */
let sent: string[];
/** Sends that fail from this one on, as if the tab was closed. */
let closedAfter: number;
let committed: boolean;
let taken: boolean;
/** How often the second step is still too early. */
let early: number;
const calls: Call[] = [];

beforeEach(() => {
	freshSettings();
	sent = [];
	calls.length = 0;
	closedAfter = 9;
	early = 0;
	committed = taken = false;
	app.status = { network: 'test', available: '1000' } as Status;
	fakeNode({
		quote: ([call]: Call[]) => {
			const { functionName } = decodeFunctionData({ abi: NAMES_ABI, data: call.input as Hex });
			if (functionName === 'commit') return fine;
			if (taken) return refusal('Taken');
			if (!committed) return refusal('NoCommitment');
			return early-- > 0 ? refusal('CommitmentTooNew', [1_800_000_060n]) : fine;
		},
		send: (_: Key, [call]: Call[]) => {
			const { functionName } = decodeFunctionData({ abi: NAMES_ABI, data: call.input as Hex });
			if (sent.length >= closedAfter) throw new Error('wrong_password');
			sent.push(functionName);
			calls.push(call);
			if (functionName === 'commit') committed = true;
			return functionName;
		},
		transaction: (id: string) => (sent.includes(id) ? { height: 5, failed: false } : null)
	});
});

test('a name takes two steps, which belong together', async () => {
	const wanted = newRegistration('budi', 2);
	await register(key, wanted);
	expect(registration).toMatchObject({ done: 'budi.kisi', failure: undefined, step: undefined });
	expect(sent).toEqual(['commit', 'register']);
	const [commit, second] = calls.map(({ input }) => decodeFunctionData({ abi: NAMES_ABI, data: input as Hex }).args);
	expect(commit![0]).toBe(commitmentOf('budi', `0x${'1'.repeat(40)}`, wanted.secret));
	expect(second![3]).toBe(wanted.secret);
	expect(calls[1].value).toBe(fromUnits(priceOf('budi', 2)));
	expect(unfinished()).toEqual([]);
	expect(settings.stored.ownNames).toEqual(['budi']);
});

test('the secret is on the device before the first step is sent', async () => {
	closedAfter = 0;
	const wanted = newRegistration('budi', 1);
	await register(key, wanted);
	expect(registration.failure).toBeDefined();
	expect(unfinished()[0].secret).toBe(wanted.secret);
});

test('a closed tab goes on with the second step, and does not pay for the first one twice', async () => {
	closedAfter = 1;
	await register(key, newRegistration('budi', 1));
	expect(sent).toEqual(['commit']);
	closedAfter = 9;
	await register(key, unfinished()[0]);
	expect(sent).toEqual(['commit', 'register']);
	expect(registration.done).toBe('budi.kisi');
});

test('the second step waits until the first one is old enough', async () => {
	early = 2;
	const done = register(key, newRegistration('budi', 1));
	await new Promise((resolve) => setTimeout(resolve, 200));
	expect([sent, registration.step]).toEqual([['commit'], 'wait']);
	await done;
	expect(sent).toEqual(['commit', 'register']);
	expect(registration.done).toBe('budi.kisi');
});

test('a closed tab does not send the first step again while that one is too new', async () => {
	closedAfter = 1;
	await register(key, newRegistration('budi', 1));
	[closedAfter, early] = [9, 2];
	await register(key, unfinished()[0]);
	expect(sent).toEqual(['commit', 'register']);
});

test('a second step that was sent already is not sent again', async () => {
	sent = ['commit', 'register'];
	await register(key, { ...newRegistration('budi', 1), commit: 'commit', register: 'register' });
	expect(sent).toHaveLength(2);
	expect(registration.done).toBe('budi.kisi');
});

describe('nothing is left to try', () => {
	test('if somebody was faster', async () => {
		taken = true;
		await register(key, newRegistration('budi', 1));
		expect(registration.failure).toBe(t().names.takenNow('budi.kisi'));
		expect([sent, unfinished()]).toEqual([[], []]);
	});

	test('if the first step is too old', async () => {
		sent = ['commit'];
		await register(key, { ...newRegistration('budi', 1), commit: 'commit' });
		expect(registration.failure).toBe(t().names.tooOld);
		expect(unfinished()).toEqual([]);
	});
});

test('registrations of other wallets and networks stay out of sight', () => {
	const own = newRegistration('budi', 1);
	settings.stored.registrations = [own, { ...own, owner: address('2') }, { ...own, network: 'other' }];
	expect(unfinished()).toEqual([own]);
	expect(newRegistration('budi', 1).secret).not.toBe(own.secret);
});

test('the balance has to cover both steps', async () => {
	expect(await costOf('budi', 1)).toEqual({ rent: fromUnits(priceOf('budi', 1)), fees: '0.02' });
	app.status = { network: 'test', available: fromUnits(priceOf('budi', 1)) } as Status;
	expect(costOf('budi', 1)).rejects.toThrow();
});
