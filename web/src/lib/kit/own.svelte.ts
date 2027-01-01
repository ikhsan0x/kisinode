/** Shared wallets of the user, as pages show them. */
import { pick } from '../desktop/texts/index';
import { formatAmount, nameOf } from '../format';
import { latest } from '../latest.svelte';
import { app } from '../app.svelte';
import { settings } from '../settings.svelte';
import * as shared from './shared';
import { fill } from './texts/fill';
import * as texts from './texts/shared';

export interface OwnWallet extends shared.SharedWallet {
	/** In KISI. */
	balance: string;
	proposals: shared.Proposal[];
	/** Those that the user has not decided about yet. */
	waiting: shared.Proposal[];
	/** Whether this device remembers it, or a contact belongs to it. Strangers can make a
	 * wallet with anybody as an owner. */
	known: boolean;
}

const isOpen = ({ state }: shared.Proposal) => state === 'open' || state === 'ready';
/** Whether the user can still agree. */
export const waitsForUser = (proposal: shared.Proposal) =>
	proposal.state === 'open' && !proposal.approved.includes(app.address);

const details = async (wallet: shared.SharedWallet): Promise<OwnWallet> => {
	const [balance, proposals] = await Promise.all([
		shared.balanceOf(wallet.address, null),
		shared.proposalsOf(wallet)
	]);
	const { shared: remembered, contacts } = settings.stored;
	const known =
		remembered.some(({ address }) => address === wallet.address) ||
		contacts.some(({ address }) => address !== app.address && wallet.owners.includes(address));
	return { ...wallet, balance, proposals, waiting: proposals.filter(waitsForUser), known };
};

/** Asks again with every block. */
export const ownWallets = () =>
	latest(
		async () => {
			const known = settings.stored.shared.map(({ address }) => address);
			return Promise.all((await shared.ownWallets(known)).map(details));
		},
		{ timed: false }
	);

/** One of them, also for people who do not belong to it. `null` if it is not a real one. */
export const oneWallet = (address: () => string) =>
	latest(
		async () => {
			const at = address();
			const wallet = await shared.walletAt(at).catch(() => null);
			return wallet && details(wallet);
		},
		{ timed: false }
	);

/** What a proposal does, in one line, and whether that is only a payment. */
export async function lineOf(wallet: string, { id, calls }: shared.Proposal): Promise<{ line: string; pays: boolean }> {
	const text = pick(texts);
	const deeds = await Promise.all((calls ?? []).map((call) => shared.deedOf(wallet, call)));
	const [deed] = deeds;
	const say = (line: string) => ({ line, pays: false });
	if (!deed) return say(fill(text.proposal.title, id));
	// Nobody should overlook the others
	if (deeds.length > 1) return say(fill(text.proposal.several, deeds.length));
	if (deed.kind === 'people') return say(text.list.changePeople);
	if (deed.kind === 'other') return say(fill(text.proposal.oddCall, nameOf(deed.to)));
	const amount = `${formatAmount(deed.amount, 18)} ${deed.token?.symbol ?? 'KISI'}`;
	return { line: fill(text.list.pays, amount, nameOf(deed.to)), pays: true };
}

/** What the user calls a shared wallet, or what everybody sees. */
export function rememberWallet(address: string, name: string): void {
	const others = settings.stored.shared.filter((known) => known.address !== address);
	settings.set({ shared: [...others, { address, name: name.trim() || nameOf(address) }] });
}
