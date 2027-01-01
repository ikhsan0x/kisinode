import { expect, test } from 'bun:test';
import { answerCheckpoint } from '../../worker/checkpoint.ts';

const network = 'ab'.repeat(32);
const hash = `0x${'11'.repeat(32)}`;

/** Asks for the checkpoint of two servers with these answers. */
async function ask(rpc: object, explorer: string): Promise<string | null> {
	const before = globalThis.fetch;
	globalThis.fetch = (async (url: string | URL | Request) =>
		String(url).startsWith('http://rpc')
			? Response.json({ result: { network: `0x${network}`, ...rpc } })
			: Response.json({ hash: explorer })) as typeof fetch;
	try {
		const sources = { RPC_URL: 'http://rpc', EXPLORER_URL: 'http://explorer' };
		const answer = await answerCheckpoint(network, sources);
		return answer.status === 200 ? ((await answer.json()) as { block: string }).block : null;
	} finally {
		globalThis.fetch = before;
	}
}

// One test, since an answer is kept for a while
test('the checkpoint is made of what both servers agree on', async () => {
	const other = `0x${'22'.repeat(32)}`;
	expect(await ask({ height: '0x384', hash }, other)).toBeNull();
	// Nothing that could say more than a height and a hash
	expect(await ask({ height: '0x384', hash: `${hash}:1` }, `${hash}:1`)).toBeNull();
	const answer = { height: '0x384', hash, checkpoint: `900:${'22'.repeat(32)}` };
	expect(await ask(answer, hash)).toBe(`900:${'11'.repeat(32)}`);
});
