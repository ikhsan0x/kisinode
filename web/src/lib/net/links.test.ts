import { afterEach, beforeEach, expect, test } from 'bun:test';
import { Links } from './links';

const before = { socket: globalThis.WebSocket, location: globalThis.location };
let opened: { url: string; closed: boolean }[] = [];

beforeEach(() => {
	opened = [];
	globalThis.location = { href: 'https://wallet.example/app' } as Location;
	globalThis.WebSocket = class {
		static OPEN = 1;
		closed = false;
		url: string;
		constructor(url: string | URL) {
			this.url = String(url);
			opened.push(this);
		}
		send() {}
		close() {
			this.closed = true;
		}
	} as never;
});
afterEach(() => {
	globalThis.WebSocket = before.socket;
	globalThis.location = before.location;
});

test('other browsers are only met if the user wants that', () => {
	const config = { nodes: ['wss://node.example'], iceServers: [] } as never;
	const events = { connected() {}, received() {}, disconnected() {}, changed() {} };
	const rooms = () => opened.filter(({ url, closed }) => url.includes('/api/signal') && !closed).length;
	const links = new Links(config, 'ab', events, false, false);
	expect([opened.length, rooms()]).toEqual([1, 0]);
	links.setOnMap(true);
	expect(rooms()).toBe(0);
	links.setDirect(true);
	expect(rooms()).toBe(1);
	links.setDirect(false);
	expect(rooms()).toBe(0);
	// The servers stay
	expect(opened.filter(({ url, closed }) => url.includes('node.example') && !closed)).toHaveLength(1);
	links.stop();
});
