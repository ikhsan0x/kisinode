/** The state of the app: one node, one wallet, and what the pages show of them. */
import { isNoise, nameIn } from './activity';
import { loadCheckpoint, loadConfig, type KitAddresses, type NetworkConfig } from './config';
import { movedBy, nameOf } from './format';
import { isWaiting } from './hidden';
import { t } from './i18n/index.svelte';
import { kisiscan } from './kisiscan.svelte';
import { Links, type LinkInfo } from './net/links';
import type { WalletPasskey } from './node/storage';
import type {
	NodeApi,
	NodeMethod,
	Request,
	Status,
	TransactionView,
	WalletInfo,
	WorkerEvent
} from './node/types';
import type { Passkey } from './passkey';
import { rpc } from './rpc';
import { settings } from './settings.svelte';

export type Phase =
	| 'loading'
	/** The test network has not started. */
	| 'no-network'
	/** Another tab runs the node. */
	| 'other-tab'
	/** There is no wallet yet. */
	| 'welcome'
	| 'ready'
	| 'crashed';

const LOCK = 'kisinode';

/** What gives a transaction a number, see `App.checkHidden`. */
const SENDING: ReadonlySet<NodeMethod> = new Set<NodeMethod>([
	'send',
	'sendInSession',
	'openSession',
	'closeSession',
	'stake',
	'startValidator'
]);

interface Waiting {
	resolve(result: unknown): void;
	reject(error: Error): void;
}

class App {
	phase = $state<Phase>('loading');
	address = $state('');
	/** Opens the wallet. Missing if it has a password. */
	passkey = $state.raw<WalletPasskey>();
	status = $state.raw<Status>();
	slots = $state('');
	history = $state.raw<TransactionView[]>([]);
	links = $state.raw<LinkInfo[]>([]);
	storageFailed = $state(false);
	/** A node has turned this one away because of its version. */
	private refused = $state(false);
	/** Whether the network has moved on, so that this page has to be loaded again. */
	readonly outdated = $derived(
		!!this.status && (this.status.outdated || (this.refused && this.status.peers === 0))
	);
	/** Unix time in seconds, for texts such as "5 minutes ago". */
	now = $state(Date.now() / 1000);
	startedAt = 0;

	/** See `NetworkConfig`. */
	faucet = $state<string>();

	private config?: NetworkConfig;
	private worker?: Worker;
	private network?: Links;
	private waiting = new Map<number, Waiting>();
	private nextId = 1;
	private release?: () => void;
	private started = false;

	start(): void {
		if (this.started) return;
		this.started = true;
		setInterval(() => (this.now = Date.now() / 1000), 1000);
		void this.open(false);
	}

	/** How much of the chain has arrived while the node catches up, in percent. */
	get progress(): number {
		if (!this.status) return 0;
		const { snapshot, height, bestHeight } = this.status;
		return Math.floor((snapshot ?? height / Math.max(1, bestHeight)) * 100);
	}

	/** Number of the network, which every signature of a transaction contains. */
	get chainId(): number | undefined {
		return (this.config?.genesis as { chain_id: number } | null | undefined)?.chain_id;
	}

	/** Contracts for tokens, shared wallets and proofs. Missing if this network has none. */
	get kit(): KitAddresses | undefined {
		return this.config?.kit;
	}

	/** Whether the node in this browser is prepared for the upgrade at this slot. */
	knowsUpgrade(slot: number): boolean {
		return !!this.config?.upgrades.some((upgrade) => 'slot' in upgrade && upgrade.slot === slot);
	}

	/** Only opens the wallet, for a window that another website has asked for. The node may
	 * run in another tab meanwhile. Resolves to whether there is a wallet. */
	async openWallet(): Promise<boolean> {
		this.started = true;
		setInterval(() => (this.now = Date.now() / 1000), 1000);
		this.config = await loadConfig();
		kisiscan.site = this.config.explorer;
		rpc.url = this.config.rpc;
		this.startWorker();
		const wallet = await this.call('openWallet');
		if (wallet) this.enter(wallet);
		return wallet !== null;
	}

	private startWorker(): void {
		this.worker = new Worker(new URL('./node/worker.ts', import.meta.url), { type: 'module' });
		this.worker.onmessage = ({ data }: MessageEvent<WorkerEvent>) => this.heard(data);
		this.worker.onerror = () => this.crash();
	}

	/** Takes the node over from another tab. */
	takeOver(): void {
		void this.open(true);
	}

	private async open(steal: boolean): Promise<void> {
		this.phase = 'loading';
		try {
			this.config = await loadConfig();
			this.faucet = this.config.faucet;
			kisiscan.site = this.config.explorer;
			rpc.url = this.config.rpc;
			if (!this.config.genesis) {
				this.phase = 'no-network';
				return;
			}
			if (!(await this.lock(steal))) {
				this.phase = 'other-tab';
				return;
			}
			this.startWorker();
			const { genesis, upgrades } = this.config;
			const wallet = await this.call('open', JSON.stringify(genesis), JSON.stringify(upgrades));
			await settings.renewAddresses(async (text) => (await this.call('readAddress', text)).address);
			if (wallet) this.enter(wallet);
			else this.phase = 'welcome';
		} catch (error) {
			console.error(error);
			this.crash();
		}
	}

	/** Two nodes on the same storage would ruin it, so only one tab may run it. */
	private lock(steal: boolean): Promise<boolean> {
		return new Promise((resolve) => {
			const options: LockOptions = steal ? { steal: true } : { ifAvailable: true };
			navigator.locks
				.request(LOCK, options, (lock) => {
					resolve(lock !== null);
					return lock ? new Promise<void>((release) => (this.release = release)) : undefined;
				})
				.catch(() => {
					// Another tab took it
					this.shutDown();
					this.phase = 'other-tab';
				});
		});
	}

	private enter({ address, passkey }: WalletInfo): void {
		this.address = address;
		this.passkey = passkey;
		this.startedAt = Date.now() / 1000;
		this.phase = 'ready';
	}

	private crash(): void {
		this.shutDown();
		this.release?.();
		this.phase = 'crashed';
	}

	private shutDown(): void {
		this.network?.stop();
		this.worker?.terminate();
		this.network = this.worker = undefined;
		this.waiting.forEach(({ reject }) => reject(new Error('unexpected')));
		this.waiting.clear();
		this.status = undefined;
		this.links = [];
	}

	/** Asks the worker. Fails with an error whose message is a code. */
	async call<M extends NodeMethod>(
		method: M,
		...args: Parameters<NodeApi[M]>
	): Promise<ReturnType<NodeApi[M]>> {
		if (SENDING.has(method)) await this.checkHidden();
		return this.ask(method, ...args);
	}

	/** Fails while a private transaction of this wallet waits. The next one would get the
	 * same number. */
	async checkHidden(): Promise<void> {
		const isIncluded = async (id: string) => {
			try {
				return (await this.ask('transaction', id))?.height != null;
			} catch {
				// The window for websites has no node
				return !!(await rpc.ask('eth_getTransactionReceipt', `0x${id}`).catch(() => null));
			}
		};
		if (await isWaiting(this.address, isIncluded)) throw new Error('private_waiting');
	}

	private ask<M extends NodeMethod>(
		method: M,
		...args: Parameters<NodeApi[M]>
	): Promise<ReturnType<NodeApi[M]>> {
		return new Promise((resolve, reject) => {
			if (!this.worker) return reject(new Error('unexpected'));
			const id = this.nextId++;
			this.waiting.set(id, { resolve: resolve as Waiting['resolve'], reject });
			this.worker.postMessage({ id, method, args } satisfies Request<M>);
		});
	}

	private tell<M extends NodeMethod>(method: M, ...args: Parameters<NodeApi[M]>): void {
		const bytes = args.filter((arg) => arg instanceof Uint8Array).map((bytes) => bytes.buffer);
		this.worker?.postMessage({ method, args } satisfies Request<M>, bytes as ArrayBuffer[]);
	}

	private heard(event: WorkerEvent): void {
		switch (event.type) {
			case 'answer':
				this.waiting.get(event.id)?.resolve(event.result);
				this.waiting.delete(event.id);
				break;
			case 'failed':
				this.waiting.get(event.id)?.reject(new Error(event.code));
				this.waiting.delete(event.id);
				break;
			case 'send':
				this.network?.send(event.peer, event.message);
				break;
			case 'drop':
				if (event.reason === 'other_version' || event.reason === 'other_rules') this.refused = true;
				this.network?.drop(event.peer, event.reason);
				break;
			case 'handled':
				this.network?.handled(event.all);
				break;
			case 'state':
				this.status = event.status;
				this.slots = event.slots;
				if (event.history) this.replaceHistory(event.history);
				if (!this.network) {
					this.network = this.connect(event.status.network);
					void this.anchor(event.status.network);
				}
				break;
			case 'reconnect':
				this.network?.stop();
				if (this.status) this.network = this.connect(this.status.network);
				break;
			case 'storage-failed':
				this.storageFailed = true;
				break;
			case 'crashed':
				this.crash();
		}
	}

	/** Tells the node which chain is the right one. It starts without waiting for that. */
	private async anchor(network: string): Promise<void> {
		const checkpoint = await loadCheckpoint(network, this.config!);
		if (!checkpoint) return;
		const { block, seen } = checkpoint;
		try {
			await this.call('trust', block, seen, this.config!.mostMissing);
		} catch (error) {
			console.error('The checkpoint is of no use', error);
		}
	}

	private connect(network: string): Links {
		const events = {
			connected: (peer: number, outgoing: boolean) => this.tell('connected', peer, outgoing),
			received: (peer: number, message: Uint8Array) => this.tell('received', peer, message),
			disconnected: (peer: number) => this.tell('disconnected', peer),
			changed: () => (this.links = this.network?.list() ?? [])
		};
		return new Links(this.config!, network, events, settings.stored.onMap, settings.stored.direct);
	}

	async createWallet(words: string, password: string): Promise<void> {
		this.enter(await this.call('createWallet', words, password));
		this.persist();
	}

	/** Creates the wallet of a passkey, or restores it on another device. */
	async createWithPasskey({ id, secret }: Required<Passkey>): Promise<string> {
		this.enter(await this.call('createWithPasskey', id, secret));
		this.persist();
		return this.address;
	}

	/** Changes what opens the wallet. */
	async changePassword(...args: Parameters<NodeApi['changePassword']>): Promise<void> {
		this.passkey = (await this.call('changePassword', ...args)).passkey;
	}

	async changeToPasskey(...args: Parameters<NodeApi['changeToPasskey']>): Promise<string> {
		this.passkey = (await this.call('changeToPasskey', ...args)).passkey;
		return this.address;
	}

	/** Otherwise the browser may delete everything when space runs out. */
	private persist(): void {
		void navigator.storage?.persist?.();
	}

	async deleteWallet(): Promise<void> {
		this.network?.stop();
		this.network = undefined;
		await this.call('deleteWallet');
		this.status = undefined;
		this.history = [];
		this.address = '';
		this.passkey = undefined;
		settings.forgetWallet();
		this.phase = 'welcome';
	}

	setOnMap(onMap: boolean): void {
		settings.set({ onMap });
		this.network?.setOnMap(onMap);
	}

	setDirect(direct: boolean): void {
		settings.set({ direct });
		this.network?.setDirect(direct);
	}

	private replaceHistory(all: TransactionView[]): void {
		const history = all.filter((tx) => !isNoise(tx, this.address));
		const old = new Map(this.history.map((tx) => [tx.id, tx]));
		// Nothing is news while the node reads old blocks
		if (this.history.length > 0 && this.status && !this.status.syncing) {
			history.filter((tx) => tx.height !== null && !old.get(tx.id)?.height).forEach(announce);
		}
		this.history = history;
	}
}

function announce(tx: TransactionView): void {
	const { stored } = settings;
	if (tx.failed) return;
	const { text, incoming: received } = movedBy(tx, app.address);
	const wanted = received ? stored.notifyReceived : stored.notifyIncluded;
	if (!wanted || !document.hidden || Notification.permission !== 'granted') return;
	const { notifications } = t();
	try {
		new Notification(
			received ? notifications.receivedTitle(text) : notifications.includedTitle,
			{
				body: received
					? notifications.receivedBody(tx.kind === 'automatic' ? nameIn(tx, app.address) : nameOf(tx.from))
					: notifications.includedBody(text, nameOf(tx.to ?? tx.from)),
				icon: '/icons/icon-192.png',
				tag: tx.id
			}
		);
	} catch {
		// Android only allows this from a service worker
	}
}

export const app = new App();
