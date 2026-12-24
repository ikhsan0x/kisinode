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
	/** Share of the fees that does not go to the proposer. */
	communityPercent: number;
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
	proposer: string;
	bytes: number;
	gasUsed: number;
	/** Per gas. */
	baseFee: string;
	/** Everything that the senders paid on top of the values. */
	fees: string;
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
	nonce: number;
	/** Both are only known once the transaction is in a block. */
	fee: string | null;
	gasPrice: string | null;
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
	fees: string;
	transactions: TransactionView[];
}

export interface AccountView {
	address: string;
	balance: string;
	nonce: number;
	/** `community` is the pool that gets a share of all fees. */
	role: 'validator' | 'community' | null;
}

/** How busy the network is. */
export interface ActivityView {
	/** Transactions in the last `window` seconds. */
	transactions: number;
	window: number;
	/** Most transactions in one block. */
	peak: number;
	/** Per gas. */
	medianGasPrice: string;
	/** Transactions per minute of the clock. The last one is not over yet. */
	minutes: number[];
	validators: number;
}

/** Counts only the blocks on this device. */
export interface ValidatorView {
	address: string;
	blocks: number;
	transactions: number;
	earned: string;
	/** Height and Unix time of its newest block. */
	newest: [height: number, time: number] | null;
	/** Whether the current slot is its turn. */
	turn: boolean;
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
	/** The newest ones, or the newest from or to an address. */
	transactions(address: string | undefined, limit: number): TransactionView[];
	activity(minutes: number): ActivityView;
	validators(): ValidatorView[];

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
