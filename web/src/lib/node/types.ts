/** Mirrors the views in wasm/src/node.rs. Amounts are strings in KISI. */

export interface Status {
	network: string;
	chainId: number;
	height: number;
	/** Unix time of the newest block, in seconds. */
	time: number;
	firstBlock: number;
	bestHeight: number;
	peers: number;
	syncing: boolean;
	waiting: number;
	/** Changes whenever the history does. */
	historyVersion: number;
	slotSeconds: number;
	maxBlockLen: number;
	gasLimit: number;
	address: string;
	balance: string;
	available: string;
	transferFee: string;
	maxTransfer: string;
}

export interface BlockView {
	height: number;
	id: string;
	time: number;
	transactions: number;
	mine: boolean;
}

export interface TransactionView {
	id: string;
	/** Missing while the transaction waits for a block. */
	height: number | null;
	time: number | null;
	kind: 'transfer' | 'create' | 'rotate_key';
	from: string;
	to: string | null;
	value: string;
	fee: string | null;
}

export interface BlockDetails {
	height: number;
	id: string;
	time: number;
	parent: string;
	stateRoot: string;
	proposer: string;
	bytes: number;
	gasUsed: number;
	baseFee: string;
	transactions: TransactionView[];
}

export interface AccountView {
	address: string;
	balance: string;
	nonce: number;
}

/** What the page can ask the worker to do. Every call may fail with a code. */
export interface NodeApi {
	/** Opens the storage. Resolves to the address, if there is a wallet. */
	open(genesis: string): string | null;
	newPhrase(): string;
	checkPhrase(words: string): void;
	suggestWords(prefix: string): string[];
	/** Encrypts and stores the words, and starts the node. */
	createWallet(words: string, password: string): string;
	revealPhrase(password: string): string;
	changePassword(old: string, password: string): void;
	/** The encrypted wallet file, as the command line wallet uses it. */
	exportWallet(): Uint8Array;
	/** Deletes the wallet and the chain from this browser. */
	deleteWallet(): void;

	checkAddress(address: string): void;
	send(password: string, to: string, amount: string): string;
	blocks(before: number, limit: number): BlockView[];
	block(height: number): BlockDetails | null;
	transaction(id: string): TransactionView | null;
	account(address: string): AccountView;

	connected(peer: number, outgoing: boolean): void;
	received(peer: number, message: Uint8Array): void;
	disconnected(peer: number): void;
}

export type NodeMethod = keyof NodeApi;

export interface Request<M extends NodeMethod = NodeMethod> {
	/** Missing if nobody waits for the answer. */
	id?: number;
	method: M;
	args: Parameters<NodeApi[M]>;
}

export type WorkerEvent =
	| { type: 'answer'; id: number; result: unknown }
	| { type: 'failed'; id: number; code: string }
	| { type: 'send'; peer: number; message: Uint8Array<ArrayBuffer> }
	| { type: 'drop'; peer: number; reason: string }
	/** `slots` has one letter per slot, see `WebNode::slots`. */
	| { type: 'state'; status: Status; slots: string; history?: TransactionView[] }
	/** The disk no longer accepts data. The node goes on in memory. */
	| { type: 'storage-failed' }
	| { type: 'crashed'; code: string };
