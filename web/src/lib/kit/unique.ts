/** Reading unique tokens. A server tells which ones there may be. Who owns them, and
 * everything else about them, comes from the own node. */
import { app } from '../app.svelte';
import { ABIS, events, hexOf, read, written } from './contracts';
import { collectionName, mintCall } from './tokens';

/** Anybody can send tokens to anybody, so a list of them has to end somewhere. */
export const MOST_SHOWN = 60;

export interface Held {
	collection: string;
	id: bigint;
	/** Of the collection. */
	name: string;
	/** Who has made the collection. */
	creator: string;
}

/** Who has made this with the factory, or `null` if it has not. */
export async function creatorOf(address: string): Promise<string | null> {
	const creator = await read<string>(app.kit!.tokens, ABIS.KisiFactory, 'creatorOf', [await hexOf(address)]);
	return /^0x0{40}$/.test(creator) ? null : written(creator);
}

/** Who owns the token. `null` if there is none with this number. */
export const ownerOf = (collection: string, id: bigint): Promise<string | null> =>
	read<string>(collection, ABIS.KisiCollection, 'ownerOf', [id]).then(written, () => null);

/** The link of a token, as whoever made it has written it. */
export const linkOf = (collection: string, id: bigint): Promise<string> =>
	read<string>(collection, ABIS.KisiCollection, 'tokenURI', [id]);

/** How often a server is asked for new ones, in seconds. */
const NEWS = 15;

/** What a server claims was sent to this wallet, the newest last. */
async function sentToMe(): Promise<{ contract: string; id: bigint }[]> {
	const filter = { to: await hexOf(app.address) };
	// Of every contract. Tokens that are all alike have the same event with one topic less
	const seen = await events<{ tokenId: bigint }>(undefined, ABIS.KisiCollection, 'Transfer', filter, NEWS);
	return seen.map(({ address, args }) => ({ contract: address, id: args.tokenId }));
}

/** The unique tokens of this wallet, the newest first. Only those of collections from the
 * factory, because another contract could claim anything. */
export async function ownedTokens(): Promise<{ tokens: Held[]; more: boolean }> {
	const newestFirst = (await sentToMe()).reverse();
	const seen = new Map(newestFirst.map((sent) => [`${sent.contract} ${sent.id}`, sent]));
	const collections = new Map<string, Promise<Omit<Held, 'id'> | null>>();
	const describe = async (contract: string) => {
		const collection = await written(contract);
		const creator = await creatorOf(collection);
		if (!creator) return null;
		return { collection, creator, name: await collectionName(collection) };
	};
	const tokens: Held[] = [];
	for (const { contract, id } of seen.values()) {
		if (!collections.has(contract)) collections.set(contract, describe(contract));
		const collection = await collections.get(contract)!;
		if (!collection || (await ownerOf(collection.collection, id)) !== app.address) continue;
		if (tokens.length === MOST_SHOWN) return { tokens, more: true };
		tokens.push({ ...collection, id });
	}
	return { tokens, more: false };
}

export interface Minted {
	id: bigint;
	owner: string;
	uri: string;
}

/** Up to `count` tokens of a collection, from number `from` down. Destroyed ones are left
 * out. */
export async function tokensIn(collection: string, from: bigint, count: number): Promise<Minted[]> {
	const ids: bigint[] = [];
	for (let id = from; id > 0n && ids.length < count; id--) ids.push(id);
	const found = await Promise.all(
		ids.map(async (id) => {
			const owner = await ownerOf(collection, id);
			return owner ? { id, owner, uri: await linkOf(collection, id) } : null;
		})
	);
	return found.filter((token) => token !== null);
}

/** `mintMany` does not ask contracts, so a token could get lost in one. Whether this one
 * says that it can hold unique tokens. */
export async function canHold(collection: string, receiver: { address: string; hex: string }): Promise<boolean> {
	if ((await app.call('account', receiver.address)).codeBytes === null) return true;
	const { answer } = await app.call('quote', [mintCall(collection, [{ hex: receiver.hex, uri: '' }])]);
	return answer.success;
}
