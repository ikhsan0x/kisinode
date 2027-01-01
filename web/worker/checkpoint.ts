/** Tells new devices which chain is the right one, see docs/CONSENSUS.md. */
import type { Checkpoint } from '../src/lib/checkpoint';

/** Servers of the owner of this site, see `wrangler.jsonc`. */
export interface Sources {
	/** A node with JSON-RPC. */
	RPC_URL?: string;
	/** KisiScan, which has a node of its own. Has to agree, if there is one. */
	EXPLORER_URL?: string;
}

const TIMEOUT_MS = 5_000;
const KEEP_MS = 10 * 60_000;

/** The last answer, as long as this copy of the Worker lives. */
let known: { network: string; checkpoint: Checkpoint; until: number } | undefined;

interface Answer {
	result: { network: string; height: string; hash: string } | null;
}

const ask = (url: string, init?: RequestInit) =>
	fetch(url, { ...init, signal: AbortSignal.timeout(TIMEOUT_MS) });

/** `undefined` if there is none, or if the servers do not agree. */
async function find(network: string, { RPC_URL, EXPLORER_URL }: Sources): Promise<Checkpoint | undefined> {
	if (!RPC_URL) return undefined;
	const reply = await ask(RPC_URL, {
		method: 'POST',
		headers: { 'Content-Type': 'application/json' },
		body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'kisi_getCheckpoint', params: [] })
	});
	const { result } = (await reply.json()) as Answer;
	if (!result || result.network !== `0x${network}`) return undefined;
	const height = Number(result.height);
	// Anything else could make the block below say more than what is compared
	if (!Number.isSafeInteger(height) || !/^0x[0-9a-f]{64}$/.test(result.hash)) return undefined;
	if (EXPLORER_URL) {
		const other = await ask(`${EXPLORER_URL}/api/v1/blocks/${height}`);
		const { hash } = (await other.json()) as { hash?: string };
		if (hash !== result.hash) {
			console.error(`The servers do not agree about block ${height}`);
			return undefined;
		}
	}
	// Built from what both servers have named, not from a third field of one of them
	return { block: `${height}:${result.hash.slice(2)}`, seen: Math.floor(Date.now() / 1000) };
}

export async function answerCheckpoint(network: string, sources: Sources): Promise<Response> {
	if (known?.network !== network || known.until < Date.now()) {
		const checkpoint = await find(network, sources).catch(() => undefined);
		if (!checkpoint) return new Response(null, { status: 204 });
		known = { network, checkpoint, until: Date.now() + KEEP_MS };
	}
	return Response.json(known.checkpoint, { headers: { 'Cache-Control': 'public, max-age=600' } });
}
