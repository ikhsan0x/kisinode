/**
 * Connections to other nodes. Moves bytes only: the worker decides what they
 * mean. Lives on the page, because workers have no `RTCPeerConnection`.
 */
import type { NetworkConfig } from '../config';
import { Backlog, type Handled } from './backlog';
import type { FromRoom, ToRoom } from './signal';

/** Browsers to connect to, and the most to accept. */
const WANTED_BROWSERS = 4;
const MAX_BROWSERS = 8;
/** Includes the time that a phone needs to find a way through its network. */
const CONNECT_TIMEOUT_MS = 20_000;
const FIND_EVERY_MS = 30_000;
const KEEP_ALIVE_MS = 30_000;
const MAX_RETRY_MS = 60_000;
/** More than a full batch of blocks. A peer that is this slow is no help. */
const MAX_BUFFERED = 4_000_000;

export interface LinkInfo {
	peer: number;
	kind: 'server' | 'browser';
	/** Address of a server. */
	name?: string;
	since: number;
}

export interface LinkEvents {
	connected(peer: number, outgoing: boolean): void;
	received(peer: number, message: Uint8Array): void;
	disconnected(peer: number): void;
	/** The list from {@link Links.list} is different now. */
	changed(): void;
}

interface Link extends LinkInfo {
	send(message: Uint8Array<ArrayBuffer>): void;
	close(): void;
	/** Id in the signaling room. */
	member?: string;
}

/** What two browsers send each other through the room. */
interface Negotiation {
	/** Tells apart several attempts between the same two. */
	session: string;
	description?: RTCSessionDescriptionInit;
	candidate?: RTCIceCandidateInit;
}

export class Links {
	private nextPeer = 1;
	private links = new Map<number, Link>();
	private attempts = new Map<string, Attempt>();
	private backlog = new Backlog();
	private room?: WebSocket;
	private self = '';
	/** Members that broke the rules, or that turned out to be useless. */
	private avoided = new Set<string>();
	private timers = new Set<ReturnType<typeof setTimeout>>();
	private stopped = false;
	private onMap: boolean;

	constructor(
		private readonly config: NetworkConfig,
		/** Hash of the genesis, which names the room. */
		private readonly network: string,
		private readonly events: LinkEvents,
		onMap: boolean,
		/** Whether to connect with other browsers, which learn the internet address of this
		 * one. The servers are enough. */
		private direct: boolean
	) {
		this.onMap = onMap;
		for (const url of config.nodes) this.dial(url, 1_000);
		this.enter(1_000);
		this.every(FIND_EVERY_MS, () => {
			if (this.browsers() < WANTED_BROWSERS) this.tell({ type: 'find' });
		});
		this.every(KEEP_ALIVE_MS, () => {
			if (this.room?.readyState === WebSocket.OPEN) this.room.send('ping');
		});
	}

	list(): LinkInfo[] {
		return [...this.links.values()].map(({ peer, kind, name, since }) => ({
			peer,
			kind,
			name,
			since
		}));
	}

	send(peer: number, message: Uint8Array<ArrayBuffer>): void {
		const link = this.links.get(peer);
		try {
			link?.send(message);
		} catch {
			// Closed a moment ago, or the message does not fit through
			this.remove(peer);
		}
	}

	drop(peer: number, reason: string): void {
		const member = this.links.get(peer)?.member;
		if (member && reason !== 'duplicate') this.avoided.add(member);
		this.remove(peer);
	}

	/** Has to be told what the worker has done with the messages. */
	handled(all: Handled[]): void {
		this.backlog.handled(all);
	}

	/** Changing this means to introduce oneself again. */
	setOnMap(onMap: boolean): void {
		if (onMap === this.onMap) return;
		this.onMap = onMap;
		this.leave();
		this.enter(1_000);
	}

	setDirect(direct: boolean): void {
		if (direct === this.direct) return;
		this.direct = direct;
		this.leave();
		if (direct) this.enter(1_000);
		else this.hangUp();
	}

	private leave(): void {
		if (!this.room) return;
		// Closing can take a while, so do not wait for it
		this.room.onclose = this.room.onmessage = null;
		this.room.close();
		this.room = undefined;
	}

	/** Ends everything with other browsers. */
	private hangUp(): void {
		[...this.attempts.values()].forEach((attempt) => attempt.close());
		for (const { peer, kind } of [...this.links.values()]) if (kind === 'browser') this.remove(peer);
	}

	stop(): void {
		this.stopped = true;
		this.timers.forEach(clearTimeout);
		this.room?.close();
		[...this.attempts.values()].forEach((attempt) => attempt.close());
		[...this.links.keys()].forEach((peer) => this.remove(peer));
	}

	// --- Bookkeeping -------------------------------------------------------------

	private after(ms: number, action: () => void): void {
		const timer = setTimeout(() => {
			this.timers.delete(timer);
			if (!this.stopped) action();
		}, ms);
		this.timers.add(timer);
	}

	private every(ms: number, action: () => void): void {
		this.after(ms, () => {
			action();
			this.every(ms, action);
		});
	}

	private browsers(): number {
		return [...this.links.values()].filter((link) => link.kind === 'browser').length;
	}

	private add(link: Omit<Link, 'peer' | 'since'>, outgoing: boolean): number {
		const peer = this.nextPeer++;
		this.links.set(peer, { ...link, peer, since: Date.now() });
		this.events.connected(peer, outgoing);
		this.events.changed();
		return peer;
	}

	private received(peer: number, data: ArrayBuffer): void {
		// More can still arrive while the connection closes
		if (!this.links.has(peer)) return;
		if (this.backlog.add(peer, data.byteLength)) this.events.received(peer, new Uint8Array(data));
		else this.drop(peer, 'too_much');
	}

	private remove(peer: number): void {
		const link = this.links.get(peer);
		if (!link) return;
		this.links.delete(peer);
		this.backlog.forget(peer);
		link.close();
		this.events.disconnected(peer);
		this.events.changed();
	}

	// --- Servers -----------------------------------------------------------------

	private dial(url: string, delay: number): void {
		if (this.stopped) return;
		const socket = new WebSocket(url);
		socket.binaryType = 'arraybuffer';
		let peer = 0;
		let opened = 0;
		socket.onopen = () => {
			opened = Date.now();
			const send = (message: Uint8Array<ArrayBuffer>) => {
				if (socket.bufferedAmount > MAX_BUFFERED) throw new Error('too slow');
				socket.send(message);
			};
			peer = this.add(
				{ kind: 'server', name: new URL(url).host, send, close: () => socket.close() },
				true
			);
		};
		socket.onmessage = ({ data }: MessageEvent<unknown>) => {
			if (data instanceof ArrayBuffer) this.received(peer, data);
		};
		socket.onclose = () => {
			this.remove(peer);
			const lasted = opened > 0 && Date.now() - opened > MAX_RETRY_MS;
			this.after(delay, () => this.dial(url, lasted ? 1_000 : nextDelay(delay)));
		};
	}

	// --- Browsers ----------------------------------------------------------------

	private enter(delay: number): void {
		if (this.stopped || !this.direct || this.room) return;
		const url = new URL('/api/signal', location.href);
		url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:';
		url.search = new URLSearchParams({
			network: this.network,
			kind: 'web',
			map: this.onMap ? '1' : '0'
		}).toString();
		const room = new WebSocket(url);
		this.room = room;
		let welcomed = false;
		room.onmessage = ({ data }: MessageEvent<unknown>) => {
			if (typeof data !== 'string' || data === 'pong') return;
			const message = JSON.parse(data) as FromRoom;
			if (message.type === 'welcome') {
				welcomed = true;
				this.self = message.id;
			}
			void this.heard(message);
		};
		room.onclose = () => {
			this.room = undefined;
			// Existing connections do not need the room
			this.after(delay, () => this.enter(welcomed ? 1_000 : nextDelay(delay)));
		};
	}

	private tell(message: ToRoom): void {
		if (this.room?.readyState === WebSocket.OPEN) this.room.send(JSON.stringify(message));
	}

	private async heard(message: FromRoom): Promise<void> {
		switch (message.type) {
			case 'welcome':
			case 'peers':
				for (const member of message.peers) this.call(member);
				break;
			case 'relay': {
				const negotiation = message.data as Negotiation | null;
				if (typeof negotiation?.session !== 'string') return;
				const key = `${message.from}/${negotiation.session}`;
				if (!this.attempts.has(key)) {
					const offered = negotiation.description?.type === 'offer';
					const room = this.browsers() + this.attempts.size < MAX_BROWSERS;
					if (!offered || !room || this.avoided.has(message.from)) return;
					this.attempt(message.from, negotiation.session, false);
				}
				await this.attempts.get(key)?.heard(negotiation);
				break;
			}
			case 'gone':
				for (const [key, attempt] of this.attempts) {
					if (key.startsWith(`${message.id}/`)) attempt.close();
				}
		}
	}

	private call(member: string): void {
		const busy = this.browsers() + this.attempts.size >= WANTED_BROWSERS;
		const known =
			[...this.links.values()].some((link) => link.member === member) ||
			[...this.attempts.keys()].some((key) => key.startsWith(`${member}/`));
		if (busy || known || member === this.self || this.avoided.has(member)) return;
		this.attempt(member, crypto.randomUUID(), true);
	}

	private attempt(member: string, session: string, outgoing: boolean): void {
		const key = `${member}/${session}`;
		const attempt = new Attempt(this.config.iceServers, outgoing, {
			tell: (negotiation) =>
				this.tell({ type: 'relay', to: member, data: { session, ...negotiation } }),
			opened: (connection, channel) => {
				this.attempts.delete(key);
				const send = (message: Uint8Array<ArrayBuffer>) => {
					if (channel.bufferedAmount > MAX_BUFFERED) throw new Error('too slow');
					channel.send(message);
				};
				const close = () => connection.close();
				const peer = this.add({ kind: 'browser', member, send, close }, outgoing);
				channel.onmessage = ({ data }: MessageEvent<unknown>) => {
					if (data instanceof ArrayBuffer) this.received(peer, data);
				};
				channel.onclose = () => this.remove(peer);
				connection.onconnectionstatechange = () => {
					if (connection.connectionState === 'failed') this.remove(peer);
				};
			},
			failed: () => this.attempts.delete(key)
		});
		this.attempts.set(key, attempt);
	}
}

interface AttemptEvents {
	tell(negotiation: Omit<Negotiation, 'session'>): void;
	opened(connection: RTCPeerConnection, channel: RTCDataChannel): void;
	failed(): void;
}

/** One try to connect to another browser. */
class Attempt {
	private connection: RTCPeerConnection;
	private timer: ReturnType<typeof setTimeout>;
	/** Candidates that arrived before the description they belong to. */
	private early: RTCIceCandidateInit[] = [];
	private over = false;

	constructor(
		iceServers: RTCIceServer[],
		outgoing: boolean,
		private readonly events: AttemptEvents
	) {
		this.connection = new RTCPeerConnection({ iceServers });
		this.timer = setTimeout(() => this.close(), CONNECT_TIMEOUT_MS);
		this.connection.onicecandidate = ({ candidate }) => {
			if (candidate) events.tell({ candidate: candidate.toJSON() });
		};
		if (outgoing) {
			this.use(this.connection.createDataChannel('kisi'));
			void this.describe();
		} else {
			this.connection.ondatachannel = ({ channel }) => this.use(channel);
		}
	}

	async heard({ description, candidate }: Negotiation): Promise<void> {
		try {
			if (description) {
				await this.connection.setRemoteDescription(description);
				for (const candidate of this.early.splice(0)) {
					await this.connection.addIceCandidate(candidate);
				}
				if (description.type === 'offer') await this.describe();
			} else if (candidate) {
				if (this.connection.remoteDescription) await this.connection.addIceCandidate(candidate);
				else this.early.push(candidate);
			}
		} catch {
			// Nonsense from the other side, or a browser that cannot talk to ours
			this.close();
		}
	}

	close(): void {
		if (this.over) return;
		this.over = true;
		clearTimeout(this.timer);
		this.connection.close();
		this.events.failed();
	}

	private async describe(): Promise<void> {
		await this.connection.setLocalDescription();
		const description = this.connection.localDescription;
		if (description) this.events.tell({ description: description.toJSON() });
	}

	private use(channel: RTCDataChannel): void {
		channel.binaryType = 'arraybuffer';
		const open = () => {
			if (this.over) return;
			this.over = true;
			clearTimeout(this.timer);
			this.events.opened(this.connection, channel);
		};
		if (channel.readyState === 'open') open();
		else channel.onopen = open;
	}
}

function nextDelay(delay: number): number {
	return Math.min(delay * 2, MAX_RETRY_MS);
}
