/**
 * Runs the node. Checking signatures and opening the wallet block the thread for
 * a while, so none of it may happen where the page is drawn.
 */
import init, {
	WebNode,
	checkPhrase,
	newPhrase,
	openPhrase,
	passkeyPassword,
	passkeyPhrase,
	phraseAddress,
	readAddress,
	sealForPasskey,
	sealPhrase,
	suggestWords
} from '../wasm/kisi';
import { Storage, type Entry, type StoredWallet } from './storage';
import type {
	Key,
	NodeApi,
	NodeMethod,
	Request,
	Status,
	TransactionView,
	WalletInfo,
	WorkerEvent
} from './types';

const TICK_MS = 200;
/** While catching up, the history can change thousands of times. */
const HISTORY_MS = 2_000;
/** Slots that the page may show. */
const SLOTS = 78;

type Output = [peer: number, action: Uint8Array<ArrayBuffer> | string][];

let genesis = '';
let upgrades = '';
let storage: Storage;
let wallet: StoredWallet | undefined;
let node: WebNode | undefined;
let ticker: ReturnType<typeof setInterval> | undefined;

const random = (length: number) => crypto.getRandomValues(new Uint8Array(length));

function post(event: WorkerEvent, transfer: Transferable[] = []): void {
	postMessage(event, { transfer });
}

/** Errors from Rust carry a code. Anything else is a bug or a full disk. */
function codeOf(error: unknown): string {
	const message = error instanceof Error ? error.message : '';
	return /^[a-z_]+(:\d+)?$/.test(message) ? message : 'unexpected';
}

/** Tells the page what to send. */
function carryOut(output: Output): void {
	for (const [peer, what] of output) {
		if (typeof what === 'string') post({ type: 'drop', peer, reason: what });
		else post({ type: 'send', peer, message: what }, [what.buffer]);
	}
}

// --- Storage ----------------------------------------------------------------

let writing: Promise<void> | undefined;
let writable = true;
/** Whether this node is a validator. If it forgot a vote that others have seen, it
 * could vote against itself, and lose a part of the stake. So nothing leaves the
 * device before everything that came before it is on the disk. */
let careful = false;
/** What waits for that. */
let held: Output = [];

/** Writes until nothing is left. Changes that pile up meanwhile go together. */
function save(): Promise<void> {
	// `finally` runs later even if there is nothing to write. Clearing the variable
	// inside `write` could happen before it is set, and nothing would be saved again
	writing ??= write().finally(() => (writing = undefined));
	return writing;
}

async function write(): Promise<void> {
	try {
		while (node && writable) {
			const changes = node.takeChanges() as Entry[];
			const output = held;
			held = [];
			if (changes.length > 0) await storage.writeChain(changes, careful);
			carryOut(output);
			if (changes.length === 0) return;
		}
	} catch (error) {
		// Later changes would not fit to what is on the disk, so stop for good.
		// What it holds is older, but complete
		console.error(error);
		writable = false;
		if (careful) node?.stopValidator(true);
		careful = false;
		held = [];
		post({ type: 'storage-failed' });
	}
}

// --- Node -------------------------------------------------------------------

async function start(address: string): Promise<void> {
	const create = async () => new WebNode(genesis, upgrades, address, await storage.chain(), random(16));
	try {
		node = await create();
	} catch (error) {
		if (codeOf(error) !== 'damaged') throw error;
		// Unusable, or from an earlier network. Others still have the chain
		console.error('Starting over, because the stored chain is unusable');
		await storage.clearChain();
		node = await create();
	}
	tick();
	ticker = setInterval(tick, TICK_MS);
}

function stop(): void {
	clearInterval(ticker);
	node?.free();
	node = undefined;
	lastState = '';
	lastHistory = -1;
	careful = false;
	held = [];
}

function step(action: (node: WebNode, now: number, unix: number) => unknown[]): void {
	if (!node) return;
	try {
		const output = action(node, performance.now(), Date.now()) as Output;
		if (careful) held.push(...output);
		else carryOut(output);
	} catch (error) {
		console.error(error);
		stop();
		post({ type: 'crashed', code: codeOf(error) });
		return;
	}
	void save();
}

/** The only place that reports. Doing it for every message would take several
 * times longer than handling the messages while there is a lot to catch up. */
function tick(): void {
	step((node, now, unix) => {
		const output = node.tick(now, unix);
		report(node, now, unix);
		return output;
	});
}

let lastState = '';
let lastHistory = -1;
let historyAt = 0;

/** Tells the page what has changed, if anything. */
function report(node: WebNode, now: number, unix: number): void {
	const json = node.status();
	const slots = node.slots(SLOTS, unix);
	if (json + slots === lastState) return;
	const status = JSON.parse(json) as Status;
	let history: TransactionView[] | undefined;
	const outdated = status.historyVersion !== lastHistory;
	const due = !status.syncing || now - historyAt >= HISTORY_MS;
	if (outdated && due) {
		history = JSON.parse(node.history()) as TransactionView[];
		lastHistory = status.historyVersion;
		historyAt = now;
	}
	// Otherwise nothing would bring up the history that was left out
	lastState = outdated && !due ? '' : json + slots;
	post({ type: 'state', status, slots, history });
}

function running(): WebNode {
	if (!node) throw new Error('not_running');
	return node;
}

function vault(): Uint8Array {
	if (!wallet) throw new Error('not_running');
	return wallet.vault;
}

/** The password that opens the vault. */
const passwordOf = (key: Key) => (typeof key === 'string' ? key : passkeyPassword(key));

/** Encrypts the words again and replaces the wallet on the disk. */
async function store(words: string, lock: string | [id: Uint8Array<ArrayBuffer>, secret: Uint8Array]): Promise<WalletInfo> {
	const stored: StoredWallet = {
		address: phraseAddress(words),
		vault:
			typeof lock === 'string'
				? sealPhrase(words, lock, random(40))
				: sealForPasskey(words, lock[1], random(40))
	};
	if (typeof lock !== 'string') {
		stored.passkey = { id: lock[0], holdsWallet: passkeyPhrase(lock[1]) === words };
	}
	await storage.saveWallet(stored);
	wallet = stored;
	return infoOf(stored);
}

const infoOf = ({ address, passkey }: StoredWallet): WalletInfo => ({ address, passkey });

async function create(...args: Parameters<typeof store>): Promise<WalletInfo> {
	if (wallet) throw new Error('wallet_exists');
	const info = await store(...args);
	await start(info.address);
	return info;
}

/** Puts a new transaction on the disk before the user is told, or closing the tab
 * would lose it. */
async function sent(id: string): Promise<string> {
	tick();
	await writing;
	return id;
}

/** Lets everybody know whether this node wants votes. */
async function changeRole(change: (node: WebNode) => void): Promise<void> {
	change(running());
	tick();
	while (writing) await writing;
	post({ type: 'reconnect' });
}

const plain = (hex: string) => hex.replace(/^0x/, '');

type Handlers = {
	[M in NodeMethod]: (
		...args: Parameters<NodeApi[M]>
	) => ReturnType<NodeApi[M]> | Promise<ReturnType<NodeApi[M]>>;
};

const handlers: Handlers = {
	async open(...rules) {
		[genesis, upgrades] = rules;
		await init();
		storage = await Storage.open();
		wallet = await storage.wallet();
		// Older versions wrote addresses in another way
		if (wallet) [wallet.address] = readAddress(wallet.address);
		if (wallet) await start(wallet.address);
		return wallet ? infoOf(wallet) : null;
	},

	async trust(...checkpoint) {
		const [block, seen, most] = checkpoint;
		try {
			running().trust(block, seen, most, Date.now());
		} catch (error) {
			if (codeOf(error) !== 'damaged' || !wallet) throw error;
			console.error('Starting over, because the stored chain is false');
			stop();
			await writing;
			await storage.clearChain();
			await start(wallet.address);
			running().trust(block, seen, most, Date.now());
			post({ type: 'reconnect' });
		}
	},

	newPhrase: () => newPhrase(random(32)),
	checkPhrase: (words) => checkPhrase(words),
	suggestWords: (prefix) => suggestWords(prefix, 4),

	createWallet: (words, password) => create(words, password),
	createWithPasskey: (id, secret) => create(passkeyPhrase(secret), [id, secret]),

	revealPhrase: (key) => openPhrase(vault(), passwordOf(key)),
	changePassword: (old, password) => store(openPhrase(vault(), passwordOf(old)), password),
	changeToPasskey: (old, id, secret) =>
		store(openPhrase(vault(), passwordOf(old)), [id, secret]),

	exportWallet(fresh) {
		if (!fresh) return vault();
		const words = openPhrase(vault(), passwordOf(fresh.key));
		return sealPhrase(words, fresh.password, random(40));
	},

	async deleteWallet() {
		stop();
		await writing;
		await storage.clear();
		wallet = undefined;
	},

	readAddress(text) {
		const [address, hex] = readAddress(text);
		return { address, hex };
	},
	quote: (to, amount, input) => JSON.parse(running().quote(to, amount, plain(input))),
	read: (to, input) => JSON.parse(running().read(to, plain(input))),
	tokens: () => JSON.parse(running().tokens()),

	send: (key, to, amount, input) =>
		sent(running().send(vault(), passwordOf(key), to, amount, plain(input), random(32))),
	stake: (key, request) =>
		sent(running().stake(vault(), passwordOf(key), JSON.stringify(request), random(32))),
	quoteStake: (request) => JSON.parse(running().quoteStake(JSON.stringify(request))),
	stakes: () => JSON.parse(running().stakes()),

	blocks: (before, limit) => JSON.parse(running().blocks(before, limit)),
	block: (height) => JSON.parse(running().block(height)),
	transaction: (id) => JSON.parse(running().transaction(id)),
	account: (address) => JSON.parse(running().account(address)),
	transactions: (address, limit) => JSON.parse(running().transactions(address, limit)),
	activity: (minutes) => JSON.parse(running().activity(minutes, Date.now())),
	validators: () => JSON.parse(running().validators(Date.now())),

	async startValidator(key) {
		if (!writable) throw new Error('storage');
		careful = true;
		try {
			await changeRole((node) =>
				node.startValidator(vault(), passwordOf(key), random(48), Date.now())
			);
		} catch (error) {
			careful = running().isValidator();
			throw error;
		}
	},
	leaveValidator: (leave) => running().leaveValidator(leave),
	stopValidator: () => running().stopValidator(false),

	connected: (peer, outgoing) =>
		step((node, now, unix) => node.connected(peer, outgoing, now, unix)),
	received: (peer, message) => step((node, now, unix) => node.received(peer, message, now, unix)),
	disconnected: (peer) => step((node, now, unix) => node.disconnected(peer, now, unix))
};

addEventListener('message', async ({ data }: MessageEvent<Request>) => {
	const { id, method, args } = data;
	try {
		// The compiler cannot see that a method and its arguments belong together
		const handler = handlers[method] as (...args: unknown[]) => unknown;
		const result = await handler(...args);
		if (id !== undefined) post({ type: 'answer', id, result });
	} catch (error) {
		const code = codeOf(error);
		if (code === 'unexpected') console.error(error);
		if (id !== undefined) post({ type: 'failed', id, code });
	}
});
