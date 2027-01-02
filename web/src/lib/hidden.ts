/** Private transactions (kips/kip-21.md): only validators see them before they are in a
 * block. The node of this browser would tell everybody, so they go through the public RPC,
 * and this keeps track of them. */
import type { Hex } from 'viem';
import type { Call, ValidatorStatus } from './node/types';
import { rpc } from './rpc';
import { settings, type HiddenTransaction } from './settings.svelte';
import { isRunning } from './validator';

/** After its time, a validator may still decide on a block that it has started, and no two
 * clocks agree exactly. In seconds. */
const GRACE = 60;
/** How long this browser remembers what became of one. In seconds. */
const KEPT = 7 * 86_400;

/** Fails with one of the codes in `errors` of the texts. */
export class HiddenError extends Error {}

/** Whether these calls can be private. A new contract needs the node of this browser. And while
 * that one is a validator, it sends transactions by itself, which would get the same number. */
export const canHide = (calls: Call[], validator: ValidatorStatus | null | undefined): boolean =>
	!!rpc.url && calls.every(({ to }) => to) && !isRunning(validator);

/** Hands a signed transaction to the validators. Never shows it to anybody else instead. */
export async function sendHidden(transaction: string, sender: string): Promise<string> {
	try {
		// A node that does not know private transactions would ignore the wish
		await rpc.ask('kisi_getPrivateTransaction', `0x${'0'.repeat(64)}`);
	} catch {
		throw new HiddenError('no_private');
	}
	const hash = await rpc.ask<Hex>('kisi_sendTransaction', transaction, { private: true });
	const known = await rpc.ask<{ expires: Hex } | null>('kisi_getPrivateTransaction', hash).catch(() => null);
	const now = Date.now() / 1000;
	// It can only be gone already because it is in a block
	const until = known ? Number(known.expires) : Math.floor(now);
	const id = hash.slice(2);
	const others = settings.stored.hidden.filter((tx) => tx.id !== id && tx.until > now - KEPT);
	settings.set({ hidden: [{ id, sender, until }, ...others] });
	return id;
}

export const isOver = ({ until }: HiddenTransaction, now = Date.now() / 1000) => now > until + GRACE;

/** Whether one of this account may still get into a block. Its number is taken, which the
 * node of this browser does not know: another transaction would get the same one, and be
 * lost. `isIncluded` tells whether this browser has seen it in a block. */
export async function isWaiting(
	sender: string,
	isIncluded: (id: string) => Promise<boolean>
): Promise<boolean> {
	for (const tx of settings.stored.hidden) {
		if (tx.sender === sender && !isOver(tx) && !(await isIncluded(tx.id))) return true;
	}
	return false;
}
