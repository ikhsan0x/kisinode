/** Shared wallets, see kips/kip-17.md. */
import {
	decodeFunctionData,
	encodeAbiParameters,
	encodeEventTopics,
	encodeFunctionData,
	erc20Abi,
	hashTypedData,
	keccak256,
	type Abi,
	type Hex
} from 'viem';
import { app } from '../app.svelte';
import { fromUnits, toUnits } from '../format';
import type { Call, Key, TokenView, TransactionDetails } from '../node/types';
import { settings } from '../settings.svelte';
import { tokenOf } from '../tokens';
import { ABIS, encode, events, hexOf, randomWord, read, timeOf, written } from './contracts';

const ABI = ABIS.SharedWallet;
export const MOST_OWNERS = 16;
export const LONGEST_DAYS = 90;
/** How often a server is asked for wallets and proposals of others. */
const NEWS_SECONDS = 60;
/** Anybody can send worthless tokens, so only so many are shown. */
const MOST_TOKENS = 20;
/** And so many contracts are asked whether they are a token at all. */
const MOST_LOOKED_AT = 200;

/** In the order of the contract. */
export const STATES = ['none', 'open', 'ready', 'executed', 'cancelled', 'expired', 'outdated'] as const;
export type State = (typeof STATES)[number];

/** As the contract takes it. */
export interface RawCall {
	to: Hex;
	value: bigint;
	data: Hex;
}

const CALLS = [
	{
		type: 'tuple[]',
		components: [
			{ name: 'to', type: 'address' },
			{ name: 'value', type: 'uint256' },
			{ name: 'data', type: 'bytes' }
		]
	}
] as const;

/** What the owners agree to. The same as `hashOf` of the contract, so a list of calls from
 * elsewhere can be compared with what the contract has. */
export const hashOf = (calls: readonly RawCall[]): Hex => keccak256(encodeAbiParameters(CALLS, [calls]));

export interface PlannedWallet {
	call: Call;
	address: string;
}

/** Fails with the name of the error if there can be no such wallet. */
export async function planWallet(owners: string[], threshold: number): Promise<PlannedWallet> {
	const { wallets } = app.kit!;
	const args = [await Promise.all(owners.map(hexOf)), threshold, randomWord()];
	const address = await read<Hex>(wallets, ABIS.SharedWalletFactory, 'walletAddress', args);
	return {
		call: { to: await written(wallets), input: encode(ABIS.SharedWalletFactory, 'createWallet', args) },
		address: await written(address)
	};
}

export interface SharedWallet {
	address: string;
	owners: string[];
	threshold: number;
	version: number;
}

/** `null` if the factory has not made it. A copy of somebody else could have more owners
 * than it says. */
export async function walletAt(address: string): Promise<SharedWallet | null> {
	if (!app.kit) return null;
	const hex = await hexOf(address);
	if (!(await read<boolean>(app.kit.wallets, ABIS.SharedWalletFactory, 'isWallet', [hex]))) return null;
	const [owners, threshold, version] = await Promise.all([
		read<Hex[]>(address, ABI, 'owners'),
		read<number>(address, ABI, 'threshold'),
		read<number>(address, ABI, 'version')
	]);
	return { address: await written(address), owners: await Promise.all(owners.map(written)), threshold, version };
}

/** Shared wallets to look for at most, besides those that this device remembers. */
const MOST_WALLETS = 20;

/** Those that this wallet belongs to: first `known`, the addresses that this device
 * remembers because a server could leave some out, then those with a contact, then the newest. */
export async function ownWallets(known: string[] = []): Promise<SharedWallet[]> {
	if (!app.kit) return [];
	const own = (await hexOf(app.address)).toLowerCase();
	const factory = ABIS.SharedWalletFactory;
	const created = events<{ wallet: Hex; owners: Hex[] }>(app.kit.wallets, factory, 'WalletCreated', {}, NEWS_SECONDS);
	const seen = await created.catch(
		// Without the server, those that the device knows are better than nothing
		() => []
	);
	const named = seen.filter(({ args }) => args.owners.some((owner) => owner.toLowerCase() === own)).reverse();
	// Strangers can name anybody as an owner, and each one is asked about with every block
	const contacts = await Promise.all(settings.stored.contacts.map(({ address }) => hexOf(address).catch(() => '')));
	const people = new Set(contacts.map((hex) => hex.toLowerCase()));
	const knows = ({ args }: (typeof named)[number]) => args.owners.some((owner) => people.has(owner.toLowerCase()));
	const first = [...named.filter(knows), ...named].slice(0, MOST_WALLETS);
	const addresses = await Promise.all(named.filter((one) => first.includes(one)).map(({ args }) => written(args.wallet)));
	const all = await Promise.all([...new Set([...addresses, ...known])].map(walletAt));
	// The owners may have changed since then
	return all.filter((wallet): wallet is SharedWallet => !!wallet && wallet.owners.includes(app.address));
}

export interface Proposal {
	id: bigint;
	state: State;
	/** Who has proposed it, as a server says. Empty if this owner has not even agreed. */
	by: string;
	/** Unix time in seconds. */
	deadline: number;
	/** Owners who have agreed. */
	approved: string[];
	/** What would happen, or `null` if nobody knows. Nobody should agree then. */
	calls: RawCall[] | null;
}

interface Proposed {
	id: bigint;
	owner: Hex;
	calls: RawCall[];
}

/** Proposals of a wallet, the newest first. The contract only has the hash of the calls.
 * They come from a server, and count only if they have exactly this hash. */
export async function proposalsOf(wallet: SharedWallet, most = 50): Promise<Proposal[]> {
	const count = await read<bigint>(wallet.address, ABI, 'proposals');
	const ids: bigint[] = [];
	for (let id = count; id > 0n && ids.length < most; id--) ids.push(id);
	return findProposals(wallet, ids);
}

/** `null` if there is none with this number. */
export async function oneProposal(wallet: SharedWallet, id: bigint): Promise<Proposal | null> {
	const [proposal] = await findProposals(wallet, [id]);
	return proposal.state === 'none' ? null : proposal;
}

async function findProposals(wallet: SharedWallet, ids: bigint[]): Promise<Proposal[]> {
	const hex = await hexOf(wallet.address);
	const look = async (age: number) => {
		const seen = await events<Proposed>(hex, ABI, 'Proposed', {}, age).catch(() => []);
		return Promise.all(ids.map((id) => proposalAt(wallet, id, seen.map(({ args }) => args).filter((args) => args.id === id))));
	};
	// The calls never change, so the server only matters for those that are new
	const known = await look(Infinity);
	return known.some(({ state, calls }) => state !== 'none' && !calls) ? look(1) : known;
}

async function proposalAt(wallet: SharedWallet, id: bigint, claims: Proposed[]): Promise<Proposal> {
	const [state, callsHash, deadline] = await read<[number, Hex, number, bigint]>(wallet.address, ABI, 'proposal', [id]);
	const fitting = claims.filter(({ calls }) => hashOf(calls) === callsHash);
	// Who has agreed only means something while the owners are still the same
	const counts = ['open', 'ready'].includes(STATES[state]);
	const agrees = async (owner: string) =>
		counts && (await read<boolean>(wallet.address, ABI, 'hasApproved', [id, await hexOf(owner)]));
	const approved = await Promise.all(wallet.owners.map(agrees));
	// The contract does not tell who has proposed it, only that they have agreed
	const proposers = fitting.map(({ owner }) => read<boolean>(wallet.address, ABI, 'hasApproved', [id, owner]));
	const honest = await Promise.all(proposers);
	const by = fitting.find((_, i) => honest[i]);
	return {
		id,
		state: STATES[state],
		by: by ? await written(by.owner) : '',
		deadline: Number(deadline),
		approved: wallet.owners.filter((_, i) => approved[i]),
		calls: fitting[0]?.calls.map(({ to, value, data }) => ({ to, value, data })) ?? null
	};
}

/** Calls of this wallet as a shared one makes them. */
export const toRaw = (calls: Call[]): Promise<RawCall[]> =>
	Promise.all(
		calls.map(async ({ to, value = '0', input = '0x' }) => ({
			to: await hexOf(to!),
			value: toUnits(value),
			data: input as Hex
		}))
	);

/** The same back, for the parts of this site that explain what a call does. */
export const fromRaw = (calls: RawCall[]): Promise<Call[]> =>
	Promise.all(calls.map(async ({ to, value, data }) => ({ to: await written(to), value: fromUnits(value), input: data })));

const on = (wallet: string, name: string, args: readonly unknown[]): Call => ({
	to: wallet,
	input: encode(ABI, name, args)
});

/** `days` from now, 90 at most. */
export const proposeCall = (wallet: string, calls: RawCall[], days: number): Call => {
	// A little less than the longest time, because the block may have an earlier time
	const seconds = Math.min(days * 86_400, LONGEST_DAYS * 86_400 - 600);
	return on(wallet, 'propose', [calls, Math.floor(app.now) + seconds]);
};

/** The number that a proposal has got in this transaction. */
export function proposedIn({ logs }: TransactionDetails): bigint {
	const [topic] = encodeEventTopics({ abi: ABI, eventName: 'Proposed' });
	const log = logs.find(({ topics }) => `0x${topics[0]}` === topic)!;
	return BigInt(`0x${log.topics[1]}`);
}

export const approveCall = (wallet: string, id: bigint): Call => on(wallet, 'approve', [id]);
export const revokeCall = (wallet: string, id: bigint): Call => on(wallet, 'revoke', [id]);
export const cancelCall = (wallet: string, id: bigint): Call => on(wallet, 'cancel', [id]);
export const executeCall = (wallet: string, { id, calls }: Proposal): Call => on(wallet, 'execute', [id, calls]);

/** Makes sense of a call of a proposal. Only what this wallet fully understands is a payment
 * or a change of the people. Everything else is `other`, and could do anything. */
export type Deed =
	| { kind: 'pay'; to: string; amount: string; token: TokenView | null }
	| { kind: 'people'; owners: string[]; threshold: number }
	| { kind: 'other'; to: string; value: string; input: Hex };

export async function deedOf(wallet: string, { to, value, data }: RawCall): Promise<Deed> {
	const target = await written(to);
	if (data === '0x') return { kind: 'pay', to: target, amount: fromUnits(value), token: null };
	const other: Deed = { kind: 'other', to: target, value: fromUnits(value), input: data };
	if (value !== 0n) return other;
	if (target === wallet) {
		const args = argsOf<[Hex[], number]>(ABI, 'setOwners', data);
		if (!args) return other;
		return { kind: 'people', owners: await Promise.all(args[0].map(written)), threshold: args[1] };
	}
	const args = argsOf<[Hex, bigint]>(erc20Abi as Abi, 'transfer', data);
	const token = args && (await tokenOf(target));
	if (!token) return other;
	return { kind: 'pay', to: await written(args[0]), amount: fromUnits(args[1], token.decimals), token };
}

/** The values of a call, if it is this function and nothing is left over. */
function argsOf<T>(abi: Abi, functionName: string, data: Hex): T | null {
	try {
		const { functionName: name, args } = decodeFunctionData({ abi, data });
		if (name !== functionName || encodeFunctionData({ abi, functionName, args }) !== data.toLowerCase()) return null;
		return args as T;
	} catch {
		return null;
	}
}

/** A payment from a shared wallet. */
export async function paymentOf(to: string, amount: string, token: TokenView | null): Promise<RawCall> {
	const receiver = await hexOf(to);
	if (!token) return { to: receiver, value: toUnits(amount), data: '0x' };
	const args = [receiver, toUnits(amount, token.decimals)] as const;
	return { to: await hexOf(token.address), value: 0n, data: encodeFunctionData({ abi: erc20Abi, functionName: 'transfer', args }) };
}

/** How much a shared wallet has of KISI, or of a token. */
export async function balanceOf(wallet: string, token: TokenView | null): Promise<string> {
	if (!token) return (await app.call('account', wallet)).balance;
	const units = await read<bigint>(token.address, erc20Abi as Abi, 'balanceOf', [await hexOf(wallet)]);
	return fromUnits(units, token.decimals);
}

export interface Holding {
	token: TokenView;
	amount: string;
}

/** Tokens that a shared wallet has, as far as the user or a server know them: first those
 * that the user has in the own list, then the newest. */
export async function holdingsOf(wallet: string): Promise<{ list: Holding[]; more: boolean }> {
	const to = await hexOf(wallet);
	const arrived = events(undefined, erc20Abi as Abi, 'Transfer', { to }, NEWS_SECONDS).catch(() => []);
	const own = (await app.call('tokens')).map(({ address }) => address);
	const newest = [...new Set((await arrived).reverse().map(({ address }) => address))];
	const seen = await Promise.all(newest.slice(0, MOST_LOOKED_AT).map(written));
	const all = [...new Set([...own, ...seen])];
	const list: Holding[] = [];
	// A few at a time, because whatever is no token or is empty takes no place
	while (all.length > 0 && list.length < MOST_TOKENS) {
		const some = all.splice(0, MOST_TOKENS).map(async (address) => {
			const token = await tokenOf(address);
			return token && { token, amount: await balanceOf(wallet, token).catch(() => '0') };
		});
		for (const found of await Promise.all(some)) if (found && found.amount !== '0') list.push(found);
	}
	return { list: list.slice(0, MOST_TOKENS), more: all.length > 0 || newest.length > MOST_LOOKED_AT || list.length > MOST_TOKENS };
}

/** What has happened with a proposal and when, as a server tells it. Nothing that matters
 * depends on it. */
export interface Story {
	proposed?: number;
	/** When each of them has agreed. */
	approved: Map<string, number>;
	executed?: number;
}
export async function storyOf(wallet: string, id: bigint): Promise<Story> {
	const hex = await hexOf(wallet);
	const seen = async <T>(name: string) => (await events<T & { id: bigint }>(hex, ABI, name, {}, 5)).filter(({ args }) => args.id === id);
	const [proposed, approved, executed] = await Promise.all([
		seen('Proposed'),
		seen<{ owner: Hex }>('Approved'),
		seen('Executed')
	]);
	const at = async (found: { height: number }[]) => (found.length > 0 ? timeOf(found[0].height) : undefined);
	const votes = approved.map(async ({ args, height }) => [await written(args.owner), await timeOf(height)] as const);
	return { proposed: await at(proposed), approved: new Map(await Promise.all(votes)), executed: await at(executed) };
}

/** What an owner signs so that somebody else can send the approval, see `approveFor`. */
export async function approvalHash(wallet: SharedWallet, { id, calls, deadline }: Proposal): Promise<Hex> {
	return hashTypedData({
		domain: {
			name: 'Kisi Shared Wallet',
			version: '1',
			chainId: app.status!.chainId,
			verifyingContract: await hexOf(wallet.address)
		},
		types: {
			Approval: [
				{ name: 'id', type: 'uint256' },
				{ name: 'callsHash', type: 'bytes32' },
				{ name: 'deadline', type: 'uint256' },
				{ name: 'version', type: 'uint256' }
			]
		},
		primaryType: 'Approval',
		message: { id, callsHash: hashOf(calls!), deadline: BigInt(deadline), version: BigInt(wallet.version) }
	});
}

/** Agrees without a transaction. The network has to know the key of this wallet already. */
export const signApproval = async (key: Key, wallet: SharedWallet, proposal: Proposal): Promise<string> =>
	app.call('signHash', key, await approvalHash(wallet, proposal), false);

export async function approveForCall(wallet: string, id: bigint, owner: string, signature: string): Promise<Call> {
	return on(wallet, 'approveFor', [id, await hexOf(owner), `0x${signature.trim().replace(/^0x/, '')}`]);
}

/** The call that changes the people. It has to be proposed like any other. */
export async function ownersCall(wallet: string, owners: string[], threshold: number): Promise<RawCall> {
	const args = [await Promise.all(owners.map(hexOf)), threshold];
	return { to: await hexOf(wallet), value: 0n, data: encode(ABI, 'setOwners', args) };
}

/** What is risky about so many people and so many who have to agree. */
export function riskOf(people: number, threshold: number): 'one-is-enough' | 'nobody-may-be-missing' | null {
	if (threshold <= 1) return people > 1 ? 'one-is-enough' : 'nobody-may-be-missing';
	return threshold >= people ? 'nobody-may-be-missing' : null;
}
