/** Keeps the keys of sessions in the browser of the user, for this website only. */
import type { Hex } from './types';

const STORE = 'sessions';

/** The keys of one session, and what they were used for. */
export interface Stored {
	/** The account that has allowed it. */
	account: Hex;
	/** Number of the transaction that has opened it. */
	number: number;
	/** What the wallet has allowed. */
	root: Hex;
	seed: Uint8Array<ArrayBuffer>;
	/** Unix time in seconds. */
	expires: number;
	/** Id of the transaction that each key has signed. */
	used: Record<number, Hex>;
	/** In the smallest unit, as the website has set it. */
	maxFee?: string;
}

function open(): Promise<IDBDatabase> {
	return new Promise((resolve, reject) => {
		const request = indexedDB.open('kisinode-sdk', 1);
		request.onupgradeneeded = () => request.result.createObjectStore(STORE, { keyPath: 'account' });
		request.onsuccess = () => resolve(request.result);
		request.onerror = () => reject(request.error);
	});
}

/** Reads and writes in one step, so that two tabs cannot come in between. Resolves once
 * everything is on the disk. */
async function change<T>(work: (store: IDBObjectStore, done: (value: T) => void) => void): Promise<T> {
	const db = await open();
	try {
		return await new Promise<T>((resolve, reject) => {
			const transaction = db.transaction(STORE, 'readwrite', { durability: 'strict' });
			let result: T;
			work(transaction.objectStore(STORE), (value) => (result = value));
			transaction.oncomplete = () => resolve(result);
			transaction.onabort = () => reject(transaction.error);
		});
	} finally {
		db.close();
	}
}

export const load = (account: Hex) =>
	change<Stored | undefined>((store, done) => {
		const request = store.get(account);
		request.onsuccess = () => done(request.result);
	});

/** Stores a new session, and returns the one that was there. */
export const replace = (session: Stored) =>
	change<Stored | undefined>((store, done) => {
		const request = store.get(session.account);
		request.onsuccess = () => {
			done(request.result);
			store.put(session);
		};
	});

/** Undoes `replace`, unless something else has happened since. */
export const putBack = (rejected: Stored, before: Stored | undefined) =>
	change<void>((store) => {
		const request = store.get(rejected.account);
		request.onsuccess = () => {
			if ((request.result as Stored | undefined)?.root !== rejected.root) return;
			if (before) store.put(before);
			else store.delete(rejected.account);
		};
	});

export const forget = (account: Hex) => change<void>((store) => store.delete(account));

/** Writes down that a key of `current` is used for this transaction. `false` if it was used
 * for another one, or if this is not the current session. Then its signature must never
 * leave. */
export const reserve = ({ account, root }: Stored, key: number, id: Hex) =>
	change<boolean>((store, done) => {
		done(false);
		const request = store.get(account);
		request.onsuccess = () => {
			const session = request.result as Stored | undefined;
			// Two sessions can have the same number, if the first one was never sent
			if (session?.root !== root || (session.used[key] ?? id) !== id) return;
			session.used[key] = id;
			store.put(session);
			done(true);
		};
	});
