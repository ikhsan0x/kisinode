import { DurableObject } from 'cloudflare:workers';
import {
	NODE_KINDS,
	type FromRoom,
	type NodeKind,
	type Place,
	type ToRoom
} from '../src/lib/net/signal';
import { household } from './household';

export interface Env {
	ROOMS: DurableObjectNamespace<Room>;
	CONNECTS: RateLimit;
}

/** Session descriptions have about 1 KB, or a few with many candidates. */
const MAX_MESSAGE_LEN = 16_000;
const MAX_MEMBERS = 10_000;
/** A whole school may share one address. */
const MAX_PER_IP = 200;
/** Peers offered at once. */
const OFFERED = 8;
/** Messages per second in the long run, and in one go. */
const RATE = 5;
const BURST = 100;

/** Survives while the room sleeps, unlike everything else in memory. */
interface Member {
	id: string;
	kind: NodeKind;
	/** Only if the user wants to be on the map. */
	place?: Pick<Place, 'city' | 'country' | 'latitude' | 'longitude'>;
}

/**
 * Introduces the nodes of one network to each other. Blocks and transactions
 * never pass through here, and nothing is stored: when a node leaves, so does
 * every trace of it.
 */
export class Room extends DurableObject<Env> {
	/** Remaining messages of each member. Starting over after sleep is harmless. */
	private budgets = new Map<WebSocket, { left: number; at: number }>();

	constructor(ctx: DurableObjectState, env: Env) {
		super(ctx, env);
		// Answered without waking the room, which would cost money
		ctx.setWebSocketAutoResponse(new WebSocketRequestResponsePair('ping', 'pong'));
	}

	override async fetch(request: Request): Promise<Response> {
		const params = new URL(request.url).searchParams;
		const kind = NODE_KINDS.find((kind) => kind === params.get('kind'));
		if (!kind) return new Response('Bad request', { status: 400 });

		const ipTag = `ip:${household(request.headers.get('CF-Connecting-IP'))}`;
		const full =
			this.ctx.getWebSockets().length >= MAX_MEMBERS ||
			this.ctx.getWebSockets(ipTag).length >= MAX_PER_IP;
		if (full) return new Response('Too many connections', { status: 503 });

		const member: Member = { id: crypto.randomUUID(), kind };
		if (params.get('map') === '1') member.place = locate(request.cf);

		const { 0: client, 1: server } = new WebSocketPair();
		this.ctx.acceptWebSocket(server, [`id:${member.id}`, ipTag]);
		server.serializeAttachment(member);
		send(server, { type: 'welcome', id: member.id, peers: this.somePeers(server) });
		return new Response(null, { status: 101, webSocket: client });
	}

	override webSocketMessage(socket: WebSocket, data: string | ArrayBuffer): void {
		const message = this.withinBudget(socket) ? parse(data) : undefined;
		if (!message) {
			socket.close(1008, 'Protocol violation');
			return;
		}
		if (message.type === 'find') {
			send(socket, { type: 'peers', peers: this.somePeers(socket) });
			return;
		}
		const [target] = this.ctx.getWebSockets(`id:${message.to}`);
		const { id } = socket.deserializeAttachment() as Member;
		if (target) send(target, { type: 'relay', from: id, data: message.data });
		else send(socket, { type: 'gone', id: message.to });
	}

	override webSocketClose(socket: WebSocket): void {
		this.budgets.delete(socket);
	}

	/** Nodes per city, counting only those that agreed. */
	places(): Place[] {
		const places = new Map<string, Place>();
		for (const socket of this.ctx.getWebSockets()) {
			const { kind, place } = socket.deserializeAttachment() as Member;
			if (!place) continue;
			const key = `${place.country}/${place.city}`;
			const entry = places.get(key) ?? { ...place, nodes: { phone: 0, web: 0, server: 0 } };
			entry.nodes[kind] += 1;
			places.set(key, entry);
		}
		return [...places.values()];
	}

	private somePeers(except: WebSocket): string[] {
		const others = this.ctx.getWebSockets().filter((socket) => socket !== except);
		const chosen: string[] = [];
		while (others.length > 0 && chosen.length < OFFERED) {
			const index = Math.floor(Math.random() * others.length);
			const [socket] = others.splice(index, 1);
			chosen.push((socket.deserializeAttachment() as Member).id);
		}
		return chosen;
	}

	private withinBudget(socket: WebSocket): boolean {
		const now = Date.now();
		const { left, at } = this.budgets.get(socket) ?? { left: BURST, at: now };
		const available = Math.min(BURST, left + ((now - at) / 1000) * RATE);
		this.budgets.set(socket, { left: available - 1, at: now });
		return available >= 1;
	}
}

function send(socket: WebSocket, message: FromRoom): void {
	try {
		socket.send(JSON.stringify(message));
	} catch {
		// Closed a moment ago
	}
}

function parse(data: string | ArrayBuffer): ToRoom | undefined {
	if (typeof data !== 'string' || data.length > MAX_MESSAGE_LEN) return undefined;
	try {
		const message = JSON.parse(data) as Partial<ToRoom> | null;
		if (message?.type === 'find') return { type: 'find' };
		// What is inside `data` only matters to the receiver, which checks it
		if (message?.type === 'relay' && typeof message.to === 'string' && message.to.length <= 40) {
			return { type: 'relay', to: message.to, data: message.data };
		}
	} catch {
		// Not JSON
	}
	return undefined;
}

/** City of the internet address, never more precise than about ten kilometers. */
function locate(cf: Request['cf']): Member['place'] {
	const { city, country, latitude, longitude } = (cf ?? {}) as Partial<IncomingRequestCfProperties>;
	if (!city || !country || !latitude || !longitude) return undefined;
	const round = (degrees: string) => Math.round(Number(degrees) * 10) / 10;
	return { city, country, latitude: round(latitude), longitude: round(longitude) };
}
