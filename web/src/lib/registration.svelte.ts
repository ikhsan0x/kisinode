/** Registers a name. It takes two transactions, so that nobody can copy a name that waits
 * for its block, but it is one action for the user: the first one is sent, and once it is
 * final the second one. What the second one needs is on the device before the first one
 * leaves it, so a closed tab can go on later. */
import { decodeErrorResult, toHex } from 'viem';
import { app } from './app.svelte';
import { tryOut } from './contracts';
import { formatCost, fromUnits, toUnits } from './format';
import { explain, t } from './i18n/index.svelte';
import { hexOf } from './nameService';
import {
	COMMITMENT_SECONDS,
	NAMES_ABI,
	callData,
	commitmentOf,
	fullName,
	priceOf,
	wordOf
} from './names';
import type { Call, Key } from './node/types';
import { settings, type Registration } from './settings.svelte';
import { KISI_NAMES } from './system';

const POLL_MS = 500;
/** Both steps together cost about twice the first one. The rest is room for a higher price. */
const FEE_ROOM = 4n;

export type Step = 'commit' | 'wait' | 'register';

export const registration = $state<{ label?: string; step?: Step; done?: string; failure?: string }>({});

/** Unfinished ones of this wallet on this network. */
export const unfinished = (): Registration[] =>
	settings.stored.registrations.filter(
		({ network, owner }) => network === app.status?.network && owner === app.address
	);

export const isExpired = ({ since }: Registration): boolean =>
	app.now - since > COMMITMENT_SECONDS;

function keep(change: Registration): void {
	const others = settings.stored.registrations.filter(
		({ network, owner, label }) =>
			network !== change.network || owner !== change.owner || label !== change.label
	);
	settings.set({ registrations: [...others, change] });
}

export function discard({ network, owner, label }: Registration): void {
	const registrations = settings.stored.registrations.filter(
		(other) => other.network !== network || other.owner !== owner || other.label !== label
	);
	settings.set({ registrations });
}

export function addOwnName(label: string): void {
	const { ownNames } = settings.stored;
	if (!ownNames.includes(label)) settings.set({ ownNames: [...ownNames, label] });
}

async function registerCall({ label, years, secret, owner }: Registration): Promise<Call> {
	const args = [wordOf(label), await hexOf(owner), years, secret];
	const value = fromUnits(priceOf(label, years));
	return { to: KISI_NAMES, value, input: callData('register', args) };
}

async function commitCall({ label, secret, owner }: Registration): Promise<Call> {
	const commitment = commitmentOf(label, await hexOf(owner), secret);
	return { to: KISI_NAMES, input: callData('commit', [commitment]) };
}

/** What the two steps cost, and whether the balance covers them. Fails with a text for the
 * user if it does not. */
export async function costOf(label: string, years: number): Promise<{ rent: string; fees: string }> {
	const probe = { label, years, secret: toHex(new Uint8Array(32)), owner: app.address };
	const { fee } = await tryOut([await commitCall(probe as Registration)], NAMES_ABI);
	const fees = fromUnits(toUnits(fee) * 2n);
	const rent = priceOf(label, years);
	const needed = rent + toUnits(fee) * FEE_ROOM;
	if (needed > toUnits(app.status?.available ?? '0')) {
		throw new Error(t().names.notEnough(formatCost(fromUnits(needed))));
	}
	return { rent: fromUnits(rent), fees };
}

export function newRegistration(label: string, years: number): Registration {
	return {
		network: app.status!.network,
		owner: app.address,
		label,
		years,
		secret: toHex(crypto.getRandomValues(new Uint8Array(32))),
		since: Math.floor(app.now)
	};
}

/** Waits until a block has the transaction. */
async function included(id: string): Promise<void> {
	for (;;) {
		const tx = await app.call('transaction', id);
		if (!tx) throw new Error(t().names.failed);
		if (tx.height !== null) {
			if (tx.failed) throw new Error(t().names.failed);
			return;
		}
		await new Promise((resolve) => setTimeout(resolve, POLL_MS));
	}
}

/** Why the second step does not work yet, or `null` if it does. */
async function probe(call: Call): Promise<string | null> {
	const { answer } = await app.call('quote', [call]).catch((error: Error) => {
		throw new Error(explain(error.message));
	});
	if (answer.success) return null;
	try {
		return decodeErrorResult({ abi: NAMES_ABI, data: `0x${answer.output}` }).errorName;
	} catch {
		return '';
	}
}

/** The first step, unless it was sent already. */
async function commit(key: Key, wanted: Registration): Promise<void> {
	const refused = await probe(await registerCall(wanted));
	// The first step is in a block already
	if (refused === null || refused === 'CommitmentTooNew') return;
	if (refused === 'Taken') throw new Error(t().names.takenNow(fullName(wanted.label)));
	if (refused !== 'NoCommitment') throw new Error(t().names.failed);
	const sent = wanted.commit ? await app.call('transaction', wanted.commit) : null;
	// In a block already, and still not good: it is too old
	if (sent && sent.height !== null) throw new Error(t().names.tooOld);
	if (!sent) {
		wanted.commit = await app.call('send', key, [await commitCall(wanted)]);
		keep(wanted);
	}
	await included(wanted.commit!);
}

/** Waits until the first step is old enough, see kips/kip-20.md. */
async function ripened(wanted: Registration): Promise<void> {
	const call = await registerCall(wanted);
	for (;;) {
		const refused = await probe(call);
		if (refused !== 'CommitmentTooNew') return;
		registration.step = 'wait';
		await new Promise((resolve) => setTimeout(resolve, POLL_MS));
	}
}

async function finish(key: Key, wanted: Registration): Promise<void> {
	const sent = wanted.register ? await app.call('transaction', wanted.register) : null;
	if (!sent) {
		await ripened(wanted);
		registration.step = 'register';
		wanted.register = await app.call('send', key, [await registerCall(wanted)]);
		keep(wanted);
	}
	await included(wanted.register!);
}

/** Does what is left of the two steps, with one password for both. Fails with a text for
 * the user, and leaves what can be tried again. */
export async function register(key: Key, start: Registration): Promise<void> {
	const wanted = { ...start };
	const name = fullName(wanted.label);
	Object.assign(registration, { label: wanted.label, step: 'commit', done: undefined, failure: undefined });
	keep(wanted);
	try {
		if (!wanted.register) await commit(key, wanted);
		registration.step = 'register';
		await finish(key, wanted);
		addOwnName(wanted.label);
		discard(wanted);
		registration.done = name;
	} catch (error) {
		const failure = (error as Error).message;
		// Nothing is left to try
		if ([t().names.takenNow(name), t().names.tooOld].includes(failure)) discard(wanted);
		registration.failure = /^[a-z_]+$/.test(failure) ? explain(failure) : failure;
	} finally {
		registration.step = undefined;
	}
}
