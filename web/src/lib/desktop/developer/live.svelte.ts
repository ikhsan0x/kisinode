/** Events of the chain while they happen. They come from the public node over a WebSocket,
 * because the node in the browser only tells the page about the own transactions. */
import { explainLog } from '#lib/abi.ts';
import { app } from '#lib/app.svelte.ts';
import { formatToken, nameOf } from '#lib/format.ts';
import { tokenOf } from '#lib/tokens.ts';

/** Only the newest ones stay in the list. */
const MOST = 50;
/** How far the list looks back at the beginning. */
const BLOCKS = 1_000;
const SHORTEST_PAUSE_MS = 1_000;
const LONGEST_PAUSE_MS = 60_000;

export interface LiveEvent {
	/** Place on the chain. */
	key: string;
	height: number;
	index: number;
	/** Id of the transaction. */
	transaction: string;
	contract: string;
	/** `null` if nobody knows it. */
	name: string | null;
	values: string;
}

/** As the node writes it. */
interface Log {
	address: string;
	topics: string[];
	data: string;
	blockNumber: string;
	logIndex: string;
	transactionHash: string;
}

const hex = (value: number) => `0x${value.toString(16)}`;
const newerFirst = (a: LiveEvent, b: LiveEvent) => b.height - a.height || b.index - a.index;

async function read(log: Log): Promise<LiveEvent> {
	const { address: contract } = await app.call('readAddress', log.address);
	const [event, token] = await Promise.all([
		explainLog({ address: contract, topics: log.topics, data: log.data }),
		tokenOf(contract)
	]);
	const values = (event?.args ?? []).map(({ name, type, text }) => {
		if (type === 'address') return `${name} ${nameOf(text)}`;
		// Amounts of a token would be nothing but zeros
		if (token && type === 'uint256') return `${name} ${formatToken({ ...token, units: text })}`;
		return `${name} ${text}`;
	});
	const [height, index] = [Number(log.blockNumber), Number(log.logIndex)];
	return {
		key: `${height}.${index}`,
		height,
		index,
		transaction: log.transactionHash.slice(2),
		contract,
		name: event?.name ?? null,
		values: event ? values.join(', ') : log.topics.join(' ')
	};
}

export class Live {
	state = $state<'connecting' | 'live' | 'lost'>('connecting');
	/** Of the newest block. */
	height = $state<number>();
	events = $state.raw<LiveEvent[]>([]);
	private socket?: WebSocket;
	private timer?: ReturnType<typeof setTimeout>;
	private pause = SHORTEST_PAUSE_MS;
	private closed = false;
	/** Not read yet, the oldest first. */
	private waiting: Log[] = [];
	private reading = false;

	/** `contract` is hexadecimal. Without one, all of them count. */
	constructor(
		private readonly url: string,
		private readonly contract?: string
	) {
		this.open();
	}

	close(): void {
		this.closed = true;
		clearTimeout(this.timer);
		this.socket?.close();
	}

	private open(): void {
		const socket = new WebSocket(this.url.replace(/^http/, 'ws'));
		this.socket = socket;
		const ask = (id: string, method: string, ...params: unknown[]) =>
			socket.send(JSON.stringify({ jsonrpc: '2.0', id, method, params }));
		const filter = this.contract ? { address: this.contract } : {};
		/** Which subscription brings blocks. The other one brings events. */
		let blocks: string;

		socket.onopen = () => {
			ask('blocks', 'eth_subscribe', 'newHeads');
			ask('events', 'eth_subscribe', 'logs', filter);
			ask('height', 'eth_blockNumber');
		};
		socket.onmessage = ({ data }) => {
			const { id, result, params } = JSON.parse(data);
			if (id === 'blocks') blocks = result;
			else if (id === 'height' && result) {
				this.state = 'live';
				this.pause = SHORTEST_PAUSE_MS;
				this.height = Number(result);
				// Also what has happened while the connection was gone
				const from = this.events.at(0)?.height ?? Math.max(0, this.height - BLOCKS);
				ask('earlier', 'eth_getLogs', { ...filter, fromBlock: hex(from), toBlock: 'latest' });
			} else if (id === 'earlier' && result) void this.add(result);
			else if (params?.subscription === blocks) this.height = Number(params.result.number);
			else if (params) void this.add([params.result]);
		};
		socket.onclose = () => {
			if (this.closed) return;
			this.state = 'lost';
			this.timer = setTimeout(() => this.open(), this.pause);
			this.pause = Math.min(this.pause * 2, LONGEST_PAUSE_MS);
		};
	}

	/** One transaction can have thousands of events, so only those are read that the list has
	 * room for, and never more at once. */
	private async add(logs: Log[]): Promise<void> {
		this.waiting = [...this.waiting, ...logs.slice(-MOST)].slice(-MOST);
		if (this.reading) return;
		this.reading = true;
		try {
			while (this.waiting.length > 0 && !this.closed) await this.show(this.waiting.splice(0));
		} finally {
			this.reading = false;
		}
	}

	private async show(logs: Log[]): Promise<void> {
		const settled = await Promise.allSettled(logs.map(read));
		const events = settled.flatMap((result) => (result.status === 'fulfilled' ? [result.value] : []));
		const known = new Set(this.events.map(({ key }) => key));
		const fresh = events.filter(({ key }) => !known.has(key));
		if (this.closed || fresh.length === 0) return;
		this.events = [...fresh, ...this.events].sort(newerFirst).slice(0, MOST);
	}
}
