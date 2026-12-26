/** Everything this site keeps in IndexedDB. */

const NAME = 'kisinode';
const VERSION = 1;
/** Blocks and state, exactly as `RecentStore` in chain/src/recent.rs wants them. */
const CHAIN = 'chain';
const WALLET = 'wallet';
const WALLET_KEY = 'main';
/** Names whoever may write the chain. */
const OWNER_KEY = 'owner';
const SESSIONS_KEY = 'sessions';
/** Encrypts the seeds of sessions. Scripts can use it, but not read it. */
const SEALING_KEY = 'session-key';

export type Entry = [key: Uint8Array<ArrayBuffer>, value: Uint8Array<ArrayBuffer> | undefined];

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

	/** Reads the chain and takes it over. Whoever had it before cannot write from then
	 * on. So a tab that was asleep cannot vote anymore, see `writeChain`. */
	async chain(): Promise<Entry[]> {
		const transaction = this.db.transaction([CHAIN, WALLET], 'readwrite');
		transaction.objectStore(WALLET).put(this.owner, OWNER_KEY);
		const store = transaction.objectStore(CHAIN);
		const [keys, values] = await Promise.all([
			result(store.getAllKeys() as IDBRequest<ArrayBuffer[]>),
			result(store.getAll() as IDBRequest<Uint8Array<ArrayBuffer>[]>),
			done(transaction)
		]);
		return keys.map((key, i) => [new Uint8Array(key), values[i]]);
	}

	/** Writes all changes or none, so a crash never leaves half a block. `safely` waits
	 * until they are really on the disk. */
	async writeChain(changes: Entry[], safely: boolean): Promise<void> {
		const transaction = this.db.transaction([CHAIN, WALLET], 'readwrite', {
			durability: safely ? 'strict' : 'relaxed'
		});
		const owner = transaction.objectStore(WALLET).get(OWNER_KEY);
		owner.onsuccess = () => {
			if (owner.result !== this.owner) transaction.abort();
		};
		const store = transaction.objectStore(CHAIN);
		for (const [key, value] of changes) {
			if (value) store.put(value, key);
			else store.delete(key);
		}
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
