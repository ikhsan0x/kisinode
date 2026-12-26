/** Everything this site keeps in IndexedDB. */

const NAME = 'kisinode';
const VERSION = 1;
/** Blocks and state, as a log in the format of chain/src/journal.rs. Older versions
 * kept one record per entry there. */
const CHAIN = 'chain';
const WALLET = 'wallet';
const WALLET_KEY = 'main';
/** Names whoever may write the chain. */
const OWNER_KEY = 'owner';
/** The same, but written only by versions that keep the chain as a log. So it shows
 * whether an older one had the chain in between. */
const JOURNAL_KEY = 'journal';
/** First byte of the keys of the log. */
const RECORDS = IDBKeyRange.lowerBound(new Uint8Array([0xff]));
const SESSIONS_KEY = 'sessions';
/** Encrypts the seeds of sessions. Scripts can use it, but not read it. */
const SEALING_KEY = 'session-key';

export type Entry = [key: Uint8Array<ArrayBuffer>, value: Uint8Array<ArrayBuffer>];

/** What `takeWrites` of the node returns. Everything before the second key goes. */
export type Writes = [records: Entry[], forgetBefore: Uint8Array<ArrayBuffer> | undefined];

export function putWrites(store: IDBObjectStore, [records, forgetBefore]: Writes): void {
	if (forgetBefore) store.delete(IDBKeyRange.upperBound(forgetBefore, true));
	for (const [key, value] of records) store.put(value, key);
}

export interface StoredWallet {
	address: string;
	/** The 24 words, encrypted with the password or for the passkey. */
	vault: Uint8Array;
	/** Missing if a password opens the vault. */
	passkey?: WalletPasskey;
}

export interface WalletPasskey {
	id: Uint8Array<ArrayBuffer>;
	/** The words come from the passkey. So every device that has it can restore
	 * the wallet. */
	holdsWallet: boolean;
}

/** The keys of a session, see kips/kip-3.md. What it may do is written on the chain. */
export interface StoredSession {
	/** Number of the transaction that opened it. */
	number: number;
	/** Who has asked for it. Missing if it was the user. */
	name?: string;
	/** Unix time in seconds. */
	expires: number;
	/** Encrypted. Missing if a website has the keys. */
	seed?: Uint8Array;
	iv?: Uint8Array<ArrayBuffer>;
	/** Id of the transaction that each key has signed. A key that signs a second one
	 * gives itself away, so this is written before anything is sent. */
	used: Record<number, string>;
}

function done(transaction: IDBTransaction): Promise<void> {
	return new Promise((resolve, reject) => {
		transaction.oncomplete = () => resolve();
		transaction.onabort = () => reject(transaction.error ?? new Error('taken_over'));
	});
}

function result<T>(request: IDBRequest<T>): Promise<T> {
	return new Promise((resolve, reject) => {
		request.onsuccess = () => resolve(request.result);
		request.onerror = () => reject(request.error);
	});
}

export class Storage {
	private readonly owner = crypto.randomUUID();

	private constructor(private readonly db: IDBDatabase) {}

	static async open(): Promise<Storage> {
		const request = indexedDB.open(NAME, VERSION);
		request.onupgradeneeded = () => {
			request.result.createObjectStore(CHAIN);
			request.result.createObjectStore(WALLET);
		};
		return new Storage(await result(request));
	}

	async wallet(): Promise<StoredWallet | undefined> {
		const store = this.db.transaction(WALLET).objectStore(WALLET);
		return result(store.get(WALLET_KEY) as IDBRequest<StoredWallet | undefined>);
	}

	/** Resolves once the wallet is really on the disk. */
	async saveWallet(wallet: StoredWallet): Promise<void> {
		const transaction = this.db.transaction(WALLET, 'readwrite', { durability: 'strict' });
		transaction.objectStore(WALLET).put(wallet, WALLET_KEY);
		await done(transaction);
	}

	async sessions(): Promise<StoredSession[]> {
		const store = this.db.transaction(WALLET).objectStore(WALLET);
		return (await result(store.get(SESSIONS_KEY) as IDBRequest<StoredSession[] | undefined>)) ?? [];
	}

	/** Reads and writes them in one step, because another tab may do the same. Nothing
	 * changes if `change` fails. Resolves once they are really on the disk. */
	async changeSessions(change: (sessions: StoredSession[]) => StoredSession[]): Promise<void> {
		const transaction = this.db.transaction(WALLET, 'readwrite', { durability: 'strict' });
		const store = transaction.objectStore(WALLET);
		const request = store.get(SESSIONS_KEY) as IDBRequest<StoredSession[] | undefined>;
		let failure: unknown;
		request.onsuccess = () => {
			try {
				store.put(change(request.result ?? []), SESSIONS_KEY);
			} catch (error) {
				failure = error;
				transaction.abort();
			}
		};
		await done(transaction).catch((error) => {
			throw failure ?? error;
		});
	}

	/** Made when it is needed for the first time. */
	async sealingKey(): Promise<CryptoKey> {
		const store = this.db.transaction(WALLET).objectStore(WALLET);
		const known = await result(store.get(SEALING_KEY) as IDBRequest<CryptoKey | undefined>);
		if (known) return known;
		const algorithm = { name: 'AES-GCM', length: 256 };
		const key = await crypto.subtle.generateKey(algorithm, false, ['encrypt', 'decrypt']);
		const transaction = this.db.transaction(WALLET, 'readwrite', { durability: 'strict' });
		transaction.objectStore(WALLET).put(key, SEALING_KEY);
		await done(transaction);
		return key;
	}

	/** Reads the chain, in the order of the keys, and takes it over. Whoever had it
	 * before cannot write from then on. So a tab that was asleep cannot vote anymore,
	 * see `writeChain`. */
	async chain(): Promise<Entry[]> {
		const transaction = this.db.transaction([CHAIN, WALLET], 'readwrite');
		const wallet = transaction.objectStore(WALLET);
		const store = transaction.objectStore(CHAIN);
		const owner = wallet.get(OWNER_KEY);
		const journal = wallet.get(JOURNAL_KEY);
		let keys: IDBRequest<IDBValidKey[]>;
		let values: IDBRequest<Uint8Array<ArrayBuffer>[]>;
		// Requests succeed in the order in which they were made
		journal.onsuccess = () => {
			// An older version had the chain and does not know the log, which is
			// outdated now. Voting by an old ballot could cost the stake
			if (owner.result !== journal.result) store.delete(RECORDS);
			wallet.put(this.owner, OWNER_KEY);
			wallet.put(this.owner, JOURNAL_KEY);
			keys = store.getAllKeys();
			values = store.getAll();
		};
		await done(transaction);
		return (keys!.result as ArrayBuffer[]).map((key, i) => [new Uint8Array(key), values.result[i]]);
	}

	/** Writes all of one step or none, so a crash never leaves half a block. `safely`
	 * waits until it is really on the disk. */
	async writeChain(writes: Writes, safely: boolean): Promise<void> {
		const transaction = this.db.transaction([CHAIN, WALLET], 'readwrite', {
			durability: safely ? 'strict' : 'relaxed'
		});
		const owner = transaction.objectStore(WALLET).get(OWNER_KEY);
		owner.onsuccess = () => {
			if (owner.result !== this.owner) transaction.abort();
		};
		putWrites(transaction.objectStore(CHAIN), writes);
		await done(transaction);
	}

	async clearChain(): Promise<void> {
		const transaction = this.db.transaction(CHAIN, 'readwrite');
		transaction.objectStore(CHAIN).clear();
		await done(transaction);
	}

	async clear(): Promise<void> {
		const transaction = this.db.transaction([CHAIN, WALLET], 'readwrite', {
			durability: 'strict'
		});
		transaction.objectStore(CHAIN).clear();
		transaction.objectStore(WALLET).clear();
		await done(transaction);
	}
}
