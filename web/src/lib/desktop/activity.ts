/** Rows of the own history for tables, and for files. */
import { functionName } from '#lib/abi.ts';
import { isUnsigned, partyOf, titleOf, tokenIn } from '#lib/activity.ts';
import { app } from '#lib/app.svelte.ts';
import { formatAmount, movedBy, movementOf, nameOf, shortAddress } from '#lib/format.ts';
import { t } from '#lib/i18n/index.svelte.ts';
import type { TransactionView } from '#lib/node/types.ts';
import { settings } from '#lib/settings.svelte.ts';
import type { IconName } from '#lib/ui/icons.ts';
import { pick } from './texts/index.ts';
import * as texts from './texts/wallet.ts';

const ICONS: Partial<Record<TransactionView['kind'], IconName>> = {
	create: 'file',
	rotate_key: 'key',
	open_session: 'clock',
	close_session: 'clock',
	call: 'code',
	batch: 'code',
	sponsored: 'code'
};

export interface Described {
	icon: IconName;
	what: string;
	/** Such as `to Dewi`. */
	who: string;
	/** Of the person, contract or validator, if there is exactly one. */
	party: string | null;
	/** With a sign, if something came or went. */
	amount: string;
	/** Short address of the token, if it was one. Anybody can copy its symbol. */
	token?: string;
}

export function describe(tx: TransactionView, address: string): Described {
	const text = pick(texts).table;
	const { text: moved, incoming } = movedBy(tx, address);
	const { token } = movementOf(tx, address);
	const payment = {
		token: token && moved && !tx.failed ? shortAddress(token) : undefined,
		icon: incoming ? ('down' as const) : ('up' as const),
		what: incoming ? t().history.in : t().history.out,
		amount: moved && !tx.failed ? `${incoming ? '+' : '−'}${moved}` : ''
	};
	const party = partyOf(tx, address);
	const steps = tx.steps.length;
	if (tx.kind === 'automatic') return { ...payment, icon: 'clock', who: titleOf(tx), party: null };
	if (tx.dispersed) {
		if (!incoming) return { ...payment, who: text.people(tx.dispersed.payments.length), party: null };
		return { ...payment, who: text.from(nameOf(tx.from)), party };
	}
	if (isUnsigned(tx, address)) {
		return { ...payment, what: text.unsigned, who: text.from(nameOf(tx.from)), party };
	}
	if (tx.kind === 'transfer' || (tx.kind === 'call' && tokenIn(tx, address)) || (incoming && steps)) {
		const name = party ? nameOf(party) : '';
		return { ...payment, who: incoming ? text.from(name) : text.to(name), party };
	}
	if (steps > 0 && tx.steps.every(({ selector, value }) => !selector && value !== '0')) {
		return { ...payment, who: text.people(steps), party: null };
	}
	// What is on its way back from a validator has not arrived yet
	const leaving = tx.kind === 'undelegate' && tx.returned;
	const other = party ?? tx.to;
	const isInside = tx.kind === 'call' || steps > 0;
	return {
		icon: ICONS[tx.kind] ?? 'shield',
		what: (tx.kind === 'call' && functionName(tx)) || t().transaction.kinds[tx.kind],
		amount: leaving ? `${formatAmount(leaving)} KISI` : payment.amount,
		who: other
			? isInside
				? text.in(nameOf(other))
				: nameOf(other)
			: tx.targets.length > 1
				? text.validators(tx.targets.length)
				: '',
		party: other
	};
}

/** What the user has paid for it. */
export const paidFee = (tx: TransactionView, address: string): string | null =>
	(tx.sponsor ?? tx.from) === address ? tx.fee : null;

export function matches(tx: TransactionView, address: string, query: string): boolean {
	const { what, who, amount, party } = describe(tx, address);
	const many = tx.dispersed?.payments.map(([to]) => to) ?? tx.steps.map(({ to }) => to);
	const steps = many.map((to) => `${to} ${nameOf(to)}`);
	const words = [what, who, amount, party, tx.id, tx.to, tx.from, ...steps];
	return words.join(' ').toLowerCase().includes(query.trim().toLowerCase());
}

/** Everything exact, and the same in every language and time zone. */
export function rowsOf(transactions: TransactionView[], address: string): string[][] {
	const text = pick(texts).csv;
	const titles = [text.time, text.what, text.with, text.address, text.amount, text.unit, text.fee];
	const rows = transactions.map((tx) => {
		const { what, who, party } = describe(tx, address);
		const { amount, symbol, incoming, token } = movementOf(tx, address);
		const isMoved = amount !== null && !tx.failed;
		return [
			tx.time === null ? '' : new Date(tx.time * 1000).toISOString(),
			what,
			party ? (settings.nameOf(party) ?? '') : who,
			party ?? (tx.dispersed?.payments.map(([to]) => to) ?? tx.steps.map(({ to }) => to)).join(' '),
			isMoved ? `${incoming || amount === '0' ? '' : '-'}${amount}` : '',
			isMoved ? symbol : '',
			paidFee(tx, address) ?? '',
			tx.time === null ? t().transaction.pending : tx.failed ? t().transaction.failed : text.done,
			tx.height === null ? '' : String(tx.height),
			tx.id,
			isMoved ? (token ?? '') : ''
		];
	});
	return [[...titles, text.state, text.block, text.id, text.token], ...rows];
}

/** Such as `kisinode-kisi7Kdw-9QmR-2026-12-26`. */
export const fileName = (): string =>
	`kisinode-${shortAddress(app.address).replace('…', '-')}-${new Date(app.now * 1000).toISOString().slice(0, 10)}`;
