/** Everything this site keeps in IndexedDB. */

const NAME = 'kisinode';
const VERSION = 1;
/** Blocks and state, exactly as `RecentStore` in chain/src/recent.rs wants them. */
const CHAIN = 'chain';
const WALLET = 'wallet';
const WALLET_KEY = 'main';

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

function done(transaction: IDBTransaction): Promise<void> {
	return new Promise((resolve, reject) => {
		transaction.oncomplete = () => resolve();
		transaction.onabort = () => reject(transaction.error);
	});
}

function result<T>(request: IDBRequest<T>): Promise<T> {
	return new Promise((resolve, reject) => {
		request.onsuccess = () => resolve(request.result);
		request.onerror = () => reject(request.error);
	});
}

export class Storage {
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

	async chain(): Promise<Entry[]> {
		const store = this.db.transaction(CHAIN).objectStore(CHAIN);
		const [keys, values] = await Promise.all([
			result(store.getAllKeys() as IDBRequest<ArrayBuffer[]>),
			result(store.getAll() as IDBRequest<Uint8Array<ArrayBuffer>[]>)
		]);
		return keys.map((key, i) => [new Uint8Array(key), values[i]]);
	}

	/** Writes all changes or none, so a crash never leaves half a block. */
	async writeChain(changes: Entry[]): Promise<void> {
		const transaction = this.db.transaction(CHAIN, 'readwrite', { durability: 'relaxed' });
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
