/** Mirrors the views in wasm/src/node.rs. Amounts are strings in KISI. */
import type { Handled } from '../net/backlog';
import type { WalletPasskey } from './storage';

/** What opens the wallet: its password, or the secret of its passkey. */
export type Key = string | Uint8Array;

export interface WalletInfo {
	address: string;
	/** Missing if the wallet has a password. */
	passkey?: WalletPasskey;
}

export interface Status {
	network: string;
	chainId: number;
	height: number;
	/** Unix time of the newest block, in seconds. */
	time: number;
	firstBlock: number;
	bestHeight: number;
	/** How much of a snapshot has arrived, from 0 to 1, while the node waits for one. */
	snapshot: number | null;
	/** Unix time of the block whose state this node has started from. It knows nothing about
	 * what happened before. */
	knownFrom: number | null;
	peers: number;
	/** Milliseconds until a peer answers. Missing until it was measured. */
	latencies: [peer: number, ms: number][];
	syncing: boolean;
	/** The network follows rules that this version of the site does not know. */
	outdated: boolean;
	/** Whether contracts can be used, or the Unix time from which they can. */
	contracts: boolean;
	contractsFrom: number | null;
	/** The same for stakes. */
	staking: boolean;
	stakingFrom: number | null;
	/** Whether sessions, batches and random numbers can be used, or the time. */
	sessions: boolean;
	sessionsFrom: number | null;
	/** The same for names, scheduled calls, random numbers on request and payments to many. */
	services: boolean;
	servicesFrom: number | null;
	/** Price per gas that the next block asks for. */
	baseFee: string;
	/** What the user has delegated, and what is on its way back. */
	delegated: string;
	unbonding: string;
	/** Most that can be delegated, with something left for later fees. */
	maxStake: string;
	waiting: number;
	/** Changes whenever the history does. */
	historyVersion: number;
	/** Unix time of slot 0, in seconds. */
	startTime: number;
	slotSeconds: number;
	maxBlockLen: number;
	gasLimit: number;
	/** Share of the fees that does not go to the proposer. */
	communityPercent: number;
	address: string;
	/** Missing if this wallet does not belong to a validator. */
	validator: ValidatorStatus | null;
	balance: string;
	available: string;
	transferFee: string;
	maxTransfer: string;
}

/** The validator of this wallet. Times are Unix times in seconds. */
export interface ValidatorStatus {
	stake: string;
	/** Whether the stake is large enough to be elected. */
	enough: boolean;
	commission: number;
	/** Has cheated, and can never vote again. */
	banned: boolean;
	/** Whether it decides on the next block. It may run on another device. */
	elected: boolean;
	/** What this device does for it. `missed` is the same as `off`, but the others
	 * still count on its votes. `waits` until it is elected. */
	state: 'off' | 'missed' | 'waits' | 'votes' | 'leaving';
	/** Whether it will belong to the validators of the next period. */
	checkedIn: boolean;
	/** If it is leaving: nobody needs it anymore from then on. */
	freeFrom: number | null;
	/** The next validators are elected then. */
	nextPeriod: number;
	/** The first election that can make this device vote. */
	votesFrom: number;
	/** Why it stopped, if it did since the page was loaded. */
	ended: 'safely' | 'early' | 'other_device' | 'storage' | null;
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

export interface TokenView {
	address: string;
	name: string;
	symbol: string;
	/** One token has 10 to the power of this many units. */
	decimals: number;
}

export interface TokenBalance extends TokenView {
	/** In hexadecimal, like in every other view. */
	units: string;
}

export interface TokenPayment extends TokenBalance {
	from: string;
	to: string;
}

/** What a contract says to a call that is only tried out. Hexadecimal texts have
 * no `0x` in front. */
export interface Answer {
	success: boolean;
	/** The error, if it is one. */
	output: string;
	/** The error as text, if the contract wrote one. */
	reason: string | null;
}

/** Something to do on the chain. Several of them can go into one transaction, and then
 * all succeed or none does. */
export interface Call {
	/** Missing if `input` is the code of a new contract. */
	to?: string;
	/** In KISI. */
	value?: string;
	/** In hexadecimal. */
	input?: string;
}

/** What a session may do, or may still do. */
export interface Permissions {
	/** Unix time in seconds. */
	expires: number;
	/** Most KISI that can be spent, fees included. */
	limit: string;
	/** Whether KISI can be sent to anybody. */
	payments: boolean;
	targets: {
		contract: string;
		/** The first four bytes of their input. */
		functions: string[];
		/** Most tokens that can be sent. No limit if it is missing. */
		tokens: string | null;
	}[];
}

/** A session that is open on the chain. */
export interface SessionView extends Permissions {
	number: number;
	/** Key for the next transaction, counted from 0. There are 256. */
	nextKey: number;
	/** Whether this device has the keys. */
	here: boolean;
	/** Who has asked for it. Missing if it was the user, or another device. */
	name?: string;
}

/** A session that can sign some calls without the password. */
export interface SessionOffer {
	number: number;
	fee: string;
	expires: number;
	name?: string;
}

/** What a transaction would cost. */
export interface Quote {
	/** Missing if the contract refuses, as told in `answer`. */
	gasLimit: number | null;
	fee: string;
	answer: Answer;
	/** Missing if the password is needed. */
	session?: SessionOffer;
}

export interface LogView {
	address: string;
	topics: string[];
	data: string;
}

export interface TransactionView {
	id: string;
	/** Missing while the transaction waits for a block. */
	height: number | null;
	time: number | null;
	kind:
		| 'transfer'
		| 'call'
		| 'create'
		| 'rotate_key'
		| 'register'
		| 'delegate'
		| 'undelegate'
		| 'withdraw'
		| 'check_in'
		| 'report'
		| 'batch'
		| 'sponsored'
		| 'open_session'
		| 'close_session'
		/** A payment of a call that a block has made by itself. `id` names no transaction. */
		| 'automatic';
	/** Names the function that is called. Missing if there is none. */
	selector: string | null;
	from: string;
	/** The new contract, if this created one. */
	to: string | null;
	value: string;
	/** Validators of a stake, and what each of them gets. */
	targets: [validator: string, amount: string][];
	/** What the sender got or took back from a stake, if that is known already. */
	returned: string | null;
	/** The calls of a batch. */
	steps: { to: string; value: string; selector: string | null; input: string }[];
	/** Who pays the fee, if it is not the sender. */
	sponsor: string | null;
	/** What a new session may do. */
	permissions: Permissions | null;
	nonce: number;
	/** Whether a contract has refused the transaction. */
	failed: boolean;
	/** Payments of tokens. Only those of the user, if the block is gone. */
	tokens: TokenPayment[];
	/** Whether there may be more of them than are listed. */
	moreTokens: boolean;
	/** Both are only known once the transaction is in a block. */
	fee: string | null;
	gasPrice: string | null;
	/** A payment to many with MultiSend: who gets how much, in KISI or in the units of
	 * the token. */
	dispersed: { token: TokenView | null; payments: [address: string, amount: string][] } | null;
}

export interface BlockDetails {
	height: number;
	id: string;
	slot: number;
	time: number;
	parent: string;
	stateRoot: string;
	transactionsRoot: string;
	witnessRoot: string;
	/** Fingerprint of the list of validators. */
	validatorsRoot: string;
	/** Version of the rules. */
	version: number;
	proposer: string;
	/** Validators whose signatures arrived with the block, and how many decided.
	 * Nobody if this node learned from a later block that this one is final. */
	signers: string[];
	validators: number;
	/** The block whose signatures prove this one, usually itself. */
	provenBy: number;
	bytes: number;
	gasUsed: number;
	baseFee: string;
	fees: string;
	/** Parts of the fees. */
	proposerFees: string;
	communityFees: string;
	/** Sum of what the transactions have moved. */
	value: string;
	transactions: TransactionView[];
}

/** Prices are per gas. */
export interface TransactionDetails extends TransactionView {
	chainId: number;
	bytes: number;
	/** Before it is in a block, only what is needed at least. */
	gasUsed: number;
	gasLimit: number;
	/** Parts of the used gas: for every transaction of this kind, and for its size. The
	 * rest is what a contract did. */
	gasStart: number;
	gasSize: number;
	/** Input of the contract, or its code. */
	input: string;
	logs: LogView[];
	/** Why a contract has refused it, as in `Answer`. */
	reason: string | null;
	output: string;
	maxFee: string;
	maxTip: string;
	/** Missing while the transaction waits, like the next two. */
	baseFee: string | null;
	slot: number | null;
	/** Place in the block, counted from 1, and the number of transactions there. */
	position: [place: number, count: number] | null;
	/** Whether a key of a session has signed. `false` if this device does not know. */
	inSession: boolean;
	/** Missing if the block is no longer on this device. */
	signature: string | null;
	/** Only the first transaction of an account brings its key. */
	publicKey: string | null;
}

export interface AccountView {
	address: string;
	/** The address as contracts and Ethereum tools write it. */
	hex: string;
	/** Length of its code, if it is a contract. */
	codeBytes: number | null;
	token: TokenView | null;
	balance: string;
	nonce: number;
	/** `community` is the pool that gets a share of all fees, and `faucet` gives some of
	 * it to new users. */
	role: 'validator' | 'community' | 'faucet' | null;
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
	/** The same for the newest block that it built or signed. */
	lastSeen: [height: number, time: number] | null;
	/** Whether it had a chance to appear since then, and did not. */
	missing: boolean;
	/** Whether the current slot is its turn. */
	turn: boolean;
}

/** Times are Unix times in seconds. */
export interface StakesView {
	/** The next period can start then. */
	nextPeriod: number;
	periodSeconds: number;
	unbondingSeconds: number;
	/** Missing as long as there is too little stake for elections and rewards. */
	rewardsFrom: number | null;
	emitted: string;
	/** What all validators and their delegators get together on the next day. */
	dailyRewards: string;
	minStake: string;
	minTotalStake: string;
	/** The ones with the most stake first. */
	validators: StakedView[];
	own: {
		delegations: [validator: string, amount: string][];
		unbonding: {
			validator: string;
			amount: string;
			/** It can be withdrawn from then on, or already. */
			ready: number | null;
		}[];
	};
}

export interface StakedView {
	address: string;
	stake: string;
	/** Percent of the rewards that the validator keeps. */
	commission: number;
	/** Percent of all votes. Zero if it does not vote now. */
	votes: number;
	/** Whether it has checked in since the period began. */
	present: boolean;
}

/** What to do about stakes. Undelegates everything without an amount. */
export type StakeRequest =
	| { delegate: [validator: string, amount: string][] }
	| { undelegate: [validator: string, amount: string | null] }
	/** Becomes a validator that keeps this percentage of the rewards. */
	| { register: [commission: number, amount: string] }
	| 'withdraw';

/** What a website wants, see kips/kip-7.md. */
export type Wish =
	| { calls: Call[] }
	/** Opens a session with keys of the website. */
	| { open: { root: string; permissions: Permissions } }
	| { close: number };

/** What a node says about the next transaction. Prices are in the smallest unit. */
export interface Prepared {
	chainId: number;
	nonce: number;
	needsPublicKey: boolean;
	gas: number;
	maxFeePerGas: string;
	maxPriorityFeePerGas: string;
}

/** What the page can ask the worker to do. Every call may fail with a code. */
export interface NodeApi {
	/** Opens the storage. Resolves to the wallet, if there is one. */
	open(genesis: string, upgrades: string): WalletInfo | null;
	/** Only opens the wallet, and never starts a node. The next four work without one. */
	openWallet(): WalletInfo | null;
	/** Returns a signed transaction in hexadecimal. */
	signWish(key: Key, prepared: Prepared, wish: Wish): string;
	/** The same wish in the encoding of the network. */
	encodeWish(wish: Wish): string;
	/** Signs 32 bytes for contracts and websites. The public key follows if `withKey`. */
	signHash(key: Key, hash: string, withKey: boolean): string;
	/** Remembers which website has the keys of a session. */
	noteSession(number: number, name: string, expires: number): Promise<void>;
	/** Who has asked for a session, if this device knows it. Works without a node. */
	sessionName(number: number): string | undefined;
	/** Names a block that belongs to the chain for sure, see `Checkpoint`. */
	trust(checkpoint: string, seen: number, mostMissing?: number): Promise<void>;
	newPhrase(): string;
	checkPhrase(words: string): void;
	suggestWords(prefix: string): string[];
	/** Encrypts and stores the words, and starts the node. */
	createWallet(words: string, password: string): WalletInfo;
	/** The same with the words that belong to a passkey. */
	createWithPasskey(id: Uint8Array<ArrayBuffer>, secret: Uint8Array): WalletInfo;
	revealPhrase(key: Key): string;
	/** Locks the wallet with a new password, or with a passkey. */
	changePassword(old: Key, password: string): WalletInfo;
	changeToPasskey(old: Key, id: Uint8Array<ArrayBuffer>, secret: Uint8Array): WalletInfo;
	/** The encrypted wallet file, as the command line wallet uses it. A wallet
	 * with a passkey needs a password for the file. */
	exportWallet(fresh?: { key: Key; password: string }): Uint8Array;
	/** Deletes the wallet and the chain from this browser. */
	deleteWallet(): void;

	/** Reads an address in either format. */
	readAddress(text: string): { address: string; hex: string };
	/** `shown` is the fee that the user has seen. Fails with `fee_risen` if it is far higher now. */
	send(key: Key, calls: Call[], shown?: string): string;
	quote(calls: Call[]): Quote;
	/** Signs with a session of this device, so without the password. */
	sendInSession(number: number, calls: Call[], shown?: string): string;
	/** Sessions of this wallet, also those of other devices. */
	sessions(): SessionView[];
	openSession(key: Key, permissions: Permissions, name?: string): string;
	/** The fee. */
	quoteSession(permissions: Permissions): string;
	closeSession(key: Key, number: number): string;
	stake(key: Key, request: StakeRequest): string;
	/** The fee. Fails if it is not possible. */
	quoteStake(request: StakeRequest): string;
	/** `null` before the first block with stakes. */
	stakes(): StakesView | null;
	/** Asks a contract something, for free. */
	read(to: string, input: string): Answer;
	/** Tokens of the user, the newest first. */
	tokens(): TokenBalance[];
	/** Also of a token that is not among those. `null` if there is none at this address. */
	tokenBalance(address: string): TokenBalance | null;
	blocks(before: number, limit: number): BlockView[];
	block(height: number): BlockDetails | null;
	transaction(id: string): TransactionDetails | null;
	account(address: string): AccountView;
	/** The newest ones, or the newest from or to an address. */
	transactions(address: string | undefined, limit: number): TransactionView[];
	activity(minutes: number): ActivityView;
	validators(): ValidatorView[];
	/** Votes with the key of this wallet, until the page is closed. Tells everybody what it
	 * runs on, see `deviceCode`. */
	startValidator(key: Key, device: number): void;
	/** Leaves the network properly, which takes up to two hours. `false` stays. */
	leaveValidator(leave: boolean): void;
	/** Stops at once. */
	stopValidator(): void;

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
	/** Messages of peers that are done. */
	| { type: 'handled'; all: Handled[] }
	/** `slots` has one letter per slot, see `WebNode::slots`. */
	| { type: 'state'; status: Status; slots: string; history?: TransactionView[] }
	/** All connections have to start again, because the node has changed its role. */
	| { type: 'reconnect' }
	/** The disk no longer accepts data. The node goes on in memory. */
	| { type: 'storage-failed' }
	| { type: 'crashed'; code: string };
