/** What the own transactions were about, for the lists of them. */
import { movementOf, nameOf } from './format';
import { t } from './i18n/index.svelte';
import type { TokenPayment, TransactionView } from './node/types';
import { KISI_SCHEDULER, KISI_VRF } from './system';
import { here } from './view';

export type Direction = 'all' | 'in' | 'out';

/** The payment of a token by or to this address. */
export function tokenIn(tx: TransactionView, address: string): TokenPayment | undefined {
	const sent = !movementOf(tx, address).incoming;
	return tx.tokens.find(({ from, to }) => (sent ? from : to) === address && from !== to);
}

/** Whom a transaction was with: a person, a contract or a validator. `null` if there was
 * nobody, or more than one. */
export function partyOf(tx: TransactionView, address: string): string | null {
	const sent = !movementOf(tx, address).incoming;
	if (tx.kind === 'automatic') return null;
	// Who has paid many is more interesting than the contract that did it
	if (tx.dispersed) return sent ? null : tx.from;
	if (!sent && tx.steps.length > 0) return tx.from;
	if (tx.kind === 'create') return tx.to;
	if (tx.kind !== 'transfer' && tx.kind !== 'call') return null;
	// Whom a token went to or came from is more interesting than its contract. But only the
	// contract says that, so it counts only in what the user has signed. Otherwise the name of
	// a contact could stand next to a payment that never was
	const token = tokenIn(tx, address);
	if (token && tx.from !== address) return tx.from;
	if (token) return sent ? token.to : token.from;
	return (sent ? tx.to : tx.from) ?? tx.from;
}

/** Whether a token says that it has moved away from the user, in a transaction of somebody
 * else. That can be true after an approval, but any contract can claim it. */
export function isUnsigned(tx: TransactionView, address: string): boolean {
	if (tx.kind === 'automatic' || tx.dispersed || tx.from === address) return false;
	return tx.kind === 'call' && !!tokenIn(tx, address) && !movementOf(tx, address).incoming;
}

/** Whether somebody else only wants to appear in the list, with a payment of nothing. People
 * copy addresses from there. */
export function isNoise(tx: TransactionView, address: string): boolean {
	if (tx.kind !== 'call' || tx.dispersed || [tx.from, tx.to, tx.sponsor].includes(address)) return false;
	const own = tx.tokens.filter(({ from, to }) => from === address || to === address);
	return own.length > 0 && own.every(({ units }) => BigInt(units) === 0n);
}

/** Name of that person or contract, or else what the transaction did. */
export function nameIn(tx: TransactionView, address: string): string {
	const party = partyOf(tx, address);
	return party ? nameOf(party) : titleOf(tx);
}

/** What a transaction with nobody in particular was. */
export function titleOf(tx: TransactionView): string {
	if (tx.kind === 'automatic') {
		if (tx.from === KISI_SCHEDULER) return t().history.scheduled;
		if (tx.from === KISI_VRF) return t().history.byRandom;
	}
	if (tx.dispersed) return t().history.many(tx.dispersed.payments.length);
	return t().transaction.kinds[tx.kind];
}

/** Where its row leads: to the transaction, or else to the block that made the payment. */
export const linkOf = ({ kind, id, height }: TransactionView): string =>
	kind === 'automatic' ? `${here('/block')}?n=${height}` : `${here('/transaction')}?id=${id}`;

export function goes(tx: TransactionView, direction: Direction, address: string): boolean {
	if (direction === 'out') return tx.from === address;
	if (direction === 'all' || tx.to === address) return true;
	// Tokens name their contract, and payments to many name nobody
	const { amount, incoming } = movementOf(tx, address);
	return tx.from !== address && incoming && amount !== null;
}
