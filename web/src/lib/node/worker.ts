/**
 * Runs the node. Checking signatures and opening the wallet block the thread for
 * a while, so none of it may happen where the page is drawn.
 */
import init, {
	WebNode,
	checkPhrase,
	encodeWish,
	newPhrase,
	openPhrase,
	passkeyPassword,
	passkeyPhrase,
	phraseAddress,
	readAddress,
	sealForPasskey,
	sealPhrase,
	signHash,
	signWish,
	suggestWords
} from '../wasm/kisi';
import { Receipts } from '../net/backlog';
import { compareFee } from './fee';
import { Storage, type StoredSession, type StoredWallet, type Writes } from './storage';
import type {
	Call,
	Key,
	NodeApi,
	NodeMethod,
	Quote,
	Request,
	SessionOffer,
	SessionView,
	Status,
	TransactionView,
	WalletInfo,
	WorkerEvent
} from './types';

const TICK_MS = 200;
/** While catching up, the history can change thousands of times. */
const HISTORY_MS = 2_000;
/** Slots that the page may show. */
const SLOTS = 180;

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
			const writes = node.takeWrites() as Writes | undefined;
			const output = held;
			held = [];
			if (writes) await storage.writeChain(writes, careful);
			carryOut(output);
			if (!writes) return;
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

const receipts = new Receipts();

function tellHandled(): void {
	const all = receipts.take();
	if (all.length > 0) post({ type: 'handled', all });
}

/** The only place that reports. Doing it for every message would take several
 * times longer than handling the messages while there is a lot to catch up. */
function tick(): void {
	tellHandled();
	step((node, now, unix) => {
		const output = node.tick(now, unix);
		report(node, now, unix);
		return output;
	});
}

let lastState = '';
let lastHistory = -1;
let historyAt = 0;
/** Whether the next history will know more tokens. */
let isPartial = false;

/** Tells the page what has changed, if anything. */
function report(node: WebNode, now: number, unix: number): void {
	const json = node.status();
	const slots = node.slots(SLOTS, unix);
	if (json + slots === lastState) return;
	const status = JSON.parse(json) as Status;
	let history: TransactionView[] | undefined;
	const outdated = status.historyVersion !== lastHistory || isPartial;
	const due = (!status.syncing && !isPartial) || now - historyAt >= HISTORY_MS;
	if (outdated && due) {
		history = JSON.parse(node.history()) as TransactionView[];
		lastHistory = status.historyVersion;
		isPartial = node.is_history_partial();
		historyAt = now;
	}
	// Otherwise nothing would bring up the history that was left out
	lastState = (outdated && !due) || isPartial ? '' : json + slots;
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

async function seal(seed: Uint8Array<ArrayBuffer>): Promise<Pick<StoredSession, 'seed' | 'iv'>> {
	const iv = random(12);
	const key = await storage.sealingKey();
	const sealed = await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, key, seed);
	return { seed: new Uint8Array(sealed), iv };
}

/** Adds a session, and forgets those that are over. */
const remember = (session: StoredSession) =>
	storage.changeSessions((sessions) => {
		const now = Date.now() / 1000;
		const others = sessions.filter(({ number, expires }) => number !== session.number && expires > now);
		return [...others, session];
	});

async function unseal({ seed, iv }: StoredSession): Promise<Uint8Array> {
	const key = await storage.sealingKey();
	const algorithm = { name: 'AES-GCM', iv: iv! };
	return new Uint8Array(await crypto.subtle.decrypt(algorithm, key, seed as BufferSource));
}

/** The first session of this device that can sign these calls. */
async function offerFor(calls: Call[]): Promise<SessionOffer | undefined> {
	const node = running();
	const next = node.nextNonce();
	// A key whose transaction got lost cannot sign another one. The password can
	const free = (await storage.sessions()).filter(
		({ number, used, seed }) => seed && !(next - number - 1 in used)
	);
	if (free.length === 0) return undefined;
	const numbers = Float64Array.from(free, ({ number }) => number);
	const offer = JSON.parse(node.sessionFor(numbers, JSON.stringify(calls))) as SessionOffer | null;
	const session = free.find(({ number }) => number === offer?.number);
	if (!offer || !session) return undefined;
	return { ...offer, expires: session.expires, name: session.name };
}

const toHex = (bytes: Uint8Array) =>
	`0x${Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('')}`;
const fromHex = (hex: string) =>
	Uint8Array.from(plain(hex).match(/../g) ?? [], (pair) => parseInt(pair, 16));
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

	async openWallet() {
		await init();
		storage = await Storage.open();
		wallet = await storage.wallet();
		if (wallet) [wallet.address] = readAddress(wallet.address);
		return wallet ? infoOf(wallet) : null;
	},
	signWish: (key, prepared, wish) =>
		toHex(signWish(vault(), passwordOf(key), JSON.stringify(prepared), JSON.stringify(wish), random(32))),
	encodeWish: (wish) => toHex(encodeWish(JSON.stringify(wish))),
	signHash: (key, hash, withKey) =>
		toHex(signHash(vault(), passwordOf(key), fromHex(hash), withKey, random(32))),
	async sessionName(number) {
		return (await storage.sessions()).find((session) => session.number === number)?.name;
	},
	noteSession: (number, name, expires) => remember({ number, name, expires, used: {} }),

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
	async quote(calls) {
		const quote = JSON.parse(running().quote(JSON.stringify(calls))) as Quote;
		return { ...quote, session: await offerFor(calls) };
	},
	read: (to, input) => JSON.parse(running().read(to, plain(input))),
	tokens: () => JSON.parse(running().tokens()),
	tokenBalance: (address) => JSON.parse(running().token_balance(address)),

	send(key, calls, shown) {
		const { fee } = JSON.parse(running().quote(JSON.stringify(calls))) as Quote;
		compareFee(fee, shown);
		return sent(running().send(vault(), passwordOf(key), JSON.stringify(calls), random(32)));
	},
	async sendInSession(number, calls, shown) {
		const offer = await offerFor(calls);
		if (offer?.number === number) compareFee(offer.fee, shown);
		const session = (await storage.sessions()).find((session) => session.number === number);
		if (!session?.seed) throw new Error('session_over');
		const seed = await unseal(session);
		const signed = running().signInSession(number, seed, JSON.stringify(calls));
		const [key, id, transaction] = signed as [number, string, Uint8Array];
		// Before anybody can see the signature, or a crash could make the key sign again
		await storage.changeSessions((sessions) => {
			const session = sessions.find((session) => session.number === number);
			if (!session || (session.used[key] ?? id) !== id) throw new Error('session_busy');
			session.used[key] = id;
			return sessions;
		});
		return sent(running().submit(transaction));
	},
	async sessions() {
		const open = JSON.parse(running().sessions()) as SessionView[];
		const own = await storage.sessions();
		return open.map((session) => {
			const known = own.find(({ number }) => number === session.number);
			return { ...session, here: known?.seed !== undefined, name: known?.name };
		});
	},
	async openSession(key, permissions, name) {
		const node = running();
		const seed = random(32);
		const session: StoredSession = {
			number: node.nextNonce(),
			name,
			expires: permissions.expires,
			used: {},
			...(await seal(seed))
		};
		// First, because a session without its keys would be of no use
		await remember(session);
		const request = JSON.stringify(permissions);
		const password = passwordOf(key);
		return sent(node.openSession(vault(), password, request, session.number, seed, random(32)));
	},
	quoteSession: (permissions) =>
		(JSON.parse(running().quoteSession(JSON.stringify(permissions))) as Quote).fee,
	closeSession: (key, number) =>
		sent(running().closeSession(vault(), passwordOf(key), number, random(32))),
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

	async startValidator(key, device) {
		if (!writable) throw new Error('storage');
		careful = true;
		try {
			await changeRole((node) =>
				node.startValidator(vault(), passwordOf(key), device, random(48), Date.now())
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
	received(peer, message) {
		const bytes = message.byteLength;
		step((node, now, unix) => node.received(peer, message, now, unix));
		if (receipts.add(peer, bytes)) tellHandled();
	},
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
