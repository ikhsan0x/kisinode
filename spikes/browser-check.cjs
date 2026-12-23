// Runs both phase 0b checks in a real Chromium. Needs `playwright`.
// Usage: node spikes/browser-check.cjs <kisi-spike-webrtc binary> <dir with state.js>
// Set LOSS (0-1) and DELAY_MS (one way) to put a bad network between the peers.
const { spawn } = require('node:child_process');
const { createSocket } = require('node:dgram');
const { createServer } = require('node:http');
const { readFileSync } = require('node:fs');
const { join, extname } = require('node:path');
const { createInterface } = require('node:readline');
const { chromium } = require('playwright');

const [, , peerBinary, stateDir] = process.argv;
const BLOCK_LEN = 100_000;
const SIZES = [1, 16_384, 65_536, BLOCK_LEN, 250_000];
const LOSS = Number(process.env.LOSS ?? 0);
const DELAY_MS = Number(process.env.DELAY_MS ?? 0);
const BLOCKS = LOSS || DELAY_MS ? 3 : 100;

// Runs inside the page
async function stateRoots() {
	const wasm = await import('/state.js');
	await wasm.default();
	return wasm.stateRoots().split(',');
}

// Runs inside the page
async function exchange({ sizes, blockLen, blocks }) {
	const pc = new RTCPeerConnection();
	const channel = pc.createDataChannel('kisi');
	channel.binaryType = 'arraybuffer';
	const received = [];
	let wake = () => {};
	channel.onmessage = ({ data }) => {
		received.push(new Uint8Array(data));
		wake();
	};
	const next = async () => {
		while (!received.length) await new Promise((resolve) => (wake = resolve));
		return received.shift();
	};
	const same = (a, b) => a.length === b.length && a.every((byte, i) => byte === b[i]);
	const random = (length) => {
		const bytes = new Uint8Array(length);
		// getRandomValues accepts at most 64 KiB per call
		for (let i = 0; i < length; i += 65_536) crypto.getRandomValues(bytes.subarray(i, i + 65_536));
		return bytes;
	};

	const started = performance.now();
	// One candidate is enough here. A real client would send them as they appear
	const firstCandidate = new Promise((resolve) => (pc.onicecandidate = resolve));
	await pc.setLocalDescription();
	await firstCandidate;
	const answer = await window.signal(JSON.stringify(pc.localDescription));
	await pc.setRemoteDescription(JSON.parse(answer));
	await new Promise((resolve) => (channel.onopen = resolve));
	const connectMs = performance.now() - started;

	const intact = {};
	for (const size of sizes) {
		const message = random(size);
		channel.send(message);
		intact[size] = same(message, await next());
	}

	// Many blocks at once, which must come back complete and in order
	const messages = Array.from({ length: blocks }, () => random(blockLen));
	const burstStarted = performance.now();
	for (const message of messages) channel.send(message);
	let intactBlocks = 0;
	for (const message of messages) intactBlocks += same(message, await next());
	const burstMs = performance.now() - burstStarted;

	const stats = [...(await pc.getStats()).values()];
	const transport = stats.find((stat) => stat.type === 'transport');
	const maxMessageSize = pc.sctp.maxMessageSize;
	channel.close();
	pc.close();
	return { connectMs, intact, intactBlocks, burstMs, maxMessageSize, transport };
}

/**
 * Forces traffic through a UDP relay that drops and delays packets both ways, by
 * replacing the native candidates in the answer. To ICE it looks like a NAT.
 */
async function throughBadNetwork(answer) {
	const { type, sdp } = JSON.parse(answer);
	const candidate = /^a=candidate:.* udp \d+ (\d+\.\d+\.\d+\.\d+) (\d+) typ host.*$/m.exec(sdp);
	const [line, host, port] = candidate;
	const outside = createSocket('udp4');
	const inside = createSocket('udp4');
	let browser;
	let closed = false;
	const forward = (socket, packet, toPort, toHost) => {
		if (Math.random() < LOSS) return;
		setTimeout(() => closed || socket.send(packet, toPort, toHost), DELAY_MS);
	};
	outside.on('message', (packet, from) => {
		browser = from;
		forward(inside, packet, Number(port), host);
	});
	inside.on('message', (packet) => browser && forward(outside, packet, browser.port, browser.address));
	await new Promise((resolve) => outside.bind(0, host, resolve));
	const relayed = line.replace(`${host} ${port}`, `${host} ${outside.address().port}`);
	const others = sdp.replace(/^a=candidate:.*\r\n/gm, '');
	return {
		answer: JSON.stringify({ type, sdp: others.replace(/^a=mid:/m, `${relayed.trim()}\r\na=mid:`) }),
		close: () => {
			closed = true;
			outside.close();
			inside.close();
		}
	};
}

async function main() {
	const types = { '.js': 'text/javascript', '.wasm': 'application/wasm' };
	const server = createServer((request, response) => {
		if (request.url === '/') return response.end('<!doctype html><title>check</title>');
		try {
			const body = readFileSync(join(stateDir, request.url));
			response.setHeader('content-type', types[extname(request.url)] ?? 'text/plain');
			response.end(body);
		} catch {
			response.statusCode = 404;
			response.end();
		}
	}).listen(0, '127.0.0.1');
	await new Promise((resolve) => server.once('listening', resolve));

	const peer = spawn(peerBinary, { stdio: ['pipe', 'pipe', 'inherit'] });
	process.once('exit', () => peer.kill());
	const lines = createInterface({ input: peer.stdout })[Symbol.asyncIterator]();
	const browser = await chromium.launch();
	let network;
	try {
		const page = await browser.newPage();
		page.on('pageerror', (error) => console.error('page error:', error));
		await page.exposeFunction('signal', async (offer) => {
			const badNetwork = LOSS > 0 || DELAY_MS > 0;
			// Without candidates the native peer cannot find a way around the relay
			const sent = badNetwork ? offer.replace(/a=candidate:.*?\\r\\n/g, '') : offer;
			peer.stdin.write(sent + '\n');
			const answer = (await lines.next()).value;
			if (!badNetwork) return answer;
			network = await throughBadNetwork(answer);
			return network.answer;
		});
		await page.goto(`http://127.0.0.1:${server.address().port}/`);

		const roots = await page.evaluate(stateRoots);
		const expected = readFileSync(join(__dirname, 'state-evm/tests/state.rs'), 'utf8').match(
			/\b[0-9a-f]{64}\b/g
		);
		const result = await page.evaluate(exchange, { sizes: SIZES, blockLen: BLOCK_LEN, blocks: BLOCKS });
		console.log(`Chromium ${browser.version()}`, JSON.stringify(result, null, 2));
		console.log('state roots:', roots);

		const rootsMatch = JSON.stringify(roots) === JSON.stringify(expected);
		const intact = Object.values(result.intact).every(Boolean) && result.intactBlocks === BLOCKS;
		console.log({ rootsMatch, intact });
		if (!rootsMatch || !intact) process.exitCode = 1;
	} finally {
		await browser.close();
		network?.close();
		peer.kill();
		server.close();
	}
}

const timer = setTimeout(() => {
	console.error('timed out');
	process.exit(1);
}, 60_000);
main()
	.catch((error) => {
		console.error(error);
		process.exitCode = 1;
	})
	.finally(() => clearTimeout(timer));
