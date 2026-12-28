/** What the pages of the explorer tell about transactions of anybody. The ones of the user
 * are in `activity.ts`. */
import { functionName } from './abi';
import { app } from './app.svelte';
import { formatAmount, formatToken, nameOf } from './format';
import { t } from './i18n/index.svelte';
import type { TransactionDetails, TransactionView } from './node/types';

const OTHERS = 'transfer call create rotate_key batch sponsored open_session close_session'.split(' ');
export const isStake = ({ kind }: TransactionView): boolean => !OTHERS.includes(kind);

/** What was paid. `null` if the transaction only did something. */
export function amountOf(tx: TransactionView): string | null {
	if (tx.returned) return `${formatAmount(tx.returned)} KISI`;
	if (tx.kind === 'transfer' || tx.value !== '0') return `${formatAmount(tx.value)} KISI`;
	// A new token belongs to its creator, which is not a payment
	if (tx.kind === 'call' && tx.tokens.length > 0) return formatToken(tx.tokens[0]);
	return null;
}

/** Name of the function that was called, or else the kind of transaction. */
export const actionOf = (tx: TransactionView): string =>
	functionName(tx) ?? t().transaction.kinds[tx.kind];

/** Who did it, in one line above the amount. */
export function headingOf(tx: TransactionView): string {
	const { transaction } = t();
	const sent = tx.from === app.address;
	const received = tx.to === app.address;
	if (tx.kind === 'create') return transaction.kinds.create;
	if (isStake(tx) || tx.steps.length > 0 || tx.kind.endsWith('_session')) {
		return sent ? '' : nameOf(tx.from);
	}
	if (tx.kind === 'rotate_key' || !tx.to) return transaction.rotated;
	if (tx.kind === 'call') return transaction.called(nameOf(tx.to));
	if (sent && received) return transaction.self;
	if (sent) return transaction.sent(nameOf(tx.to));
	if (received) return transaction.received(nameOf(tx.from));
	return transaction.between(nameOf(tx.from), nameOf(tx.to));
}

export interface FoundTransaction {
	/** `null` if this node does not know it, and missing until the node has
	 * answered. While it still catches up, the transaction may be in a block that is on its way. */
	readonly tx: TransactionView | null | undefined;
	/** Missing for a moment, while the history already knows the basics. */
	readonly details: TransactionDetails | undefined;
}

/** Looks a transaction up. Asks again with every block, since it may be in it. */
export function findTransaction(id: () => string): FoundTransaction {
	let found = $state.raw<TransactionDetails | null>();
	const height = $derived(app.status?.height);
	$effect(() => {
		void height;
		app.call('transaction', id()).then((tx) => (found = tx), () => (found = null));
	});
	const details = $derived(found?.id === id() ? found : undefined);
	const tx = $derived(details ?? app.history.find((tx) => tx.id === id()) ?? found);
	const isBehind = $derived(!app.status || app.status.syncing);
	return {
		get tx() {
			return tx === null && isBehind ? undefined : tx;
		},
		get details() {
			return details;
		}
	};
}
