/** Shared wallets, see kips/kip-17.md. */
import { encodeAbiParameters, keccak256, type Hex } from 'viem';
import { app } from '../app.svelte';
import { fromUnits, toUnits } from '../format';
import type { Call } from '../node/types';
import { ABIS, encode, events, hexOf, randomWord, read, written } from './contracts';

const ABI = ABIS.SharedWallet;
export const MOST_OWNERS = 16;
export const LONGEST_DAYS = 90;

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

/** All that this wallet belongs to, the newest first. `known` are addresses that this
 * device remembers, because a server could leave some out. */
export async function ownWallets(known: string[] = []): Promise<SharedWallet[]> {
	if (!app.kit) return [];
	const own = (await hexOf(app.address)).toLowerCase();
	const seen = await events<{ wallet: Hex; owners: Hex[] }>(app.kit.wallets, ABIS.SharedWalletFactory, 'WalletCreated').catch(
		// Without the server, those that the device knows are better than nothing
		() => []
	);
	const named = seen.filter(({ args }) => args.owners.some((owner) => owner.toLowerCase() === own));
	const addresses = await Promise.all(named.reverse().map(({ args }) => written(args.wallet)));
	const all = await Promise.all([...new Set([...addresses, ...known])].map(walletAt));
	// The owners may have changed since then
	return all.filter((wallet): wallet is SharedWallet => !!wallet && wallet.owners.includes(app.address));
}

export interface Proposal {
	id: bigint;
	state: State;
	/** Who has proposed it. */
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
	const seen = await events<Proposed>(await hexOf(wallet.address), ABI, 'Proposed').catch(() => []);
	const ids: bigint[] = [];
	for (let id = count; id > 0n && ids.length < most; id--) ids.push(id);
	return Promise.all(ids.map((id) => proposalAt(wallet, id, seen.filter(({ args }) => args.id === id).map(({ args }) => args))));
}

async function proposalAt(wallet: SharedWallet, id: bigint, claims: Proposed[]): Promise<Proposal> {
	const [state, callsHash, deadline] = await read<[number, Hex, number, bigint]>(wallet.address, ABI, 'proposal', [id]);
	const claim = claims.find(({ calls }) => hashOf(calls) === callsHash);
	// Who has agreed only means something while the owners are still the same
	const counts = ['open', 'ready'].includes(STATES[state]);
	const agrees = async (owner: string) =>
		counts && (await read<boolean>(wallet.address, ABI, 'hasApproved', [id, await hexOf(owner)]));
	const approved = await Promise.all(wallet.owners.map(agrees));
	return {
		id,
		state: STATES[state],
		by: claim ? await written(claim.owner) : '',
		deadline: Number(deadline),
		approved: wallet.owners.filter((_, i) => approved[i]),
		calls: claim?.calls.map(({ to, value, data }) => ({ to, value, data })) ?? null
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
export const approveCall = (wallet: string, id: bigint): Call => on(wallet, 'approve', [id]);
export const revokeCall = (wallet: string, id: bigint): Call => on(wallet, 'revoke', [id]);
export const cancelCall = (wallet: string, id: bigint): Call => on(wallet, 'cancel', [id]);
export const executeCall = (wallet: string, { id, calls }: Proposal): Call => on(wallet, 'execute', [id, calls]);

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
