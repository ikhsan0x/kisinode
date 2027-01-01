import { answerCheckpoint, type Sources } from './checkpoint';
import { household } from './household';
import type { Env } from './room';

export { Room } from './room';

/** Serves only what static files cannot do. See `run_worker_first`. */
export default {
	async fetch(request, env): Promise<Response> {
		const url = new URL(request.url);
		const network = url.searchParams.get('network') ?? '';
		if (request.method !== 'GET' || !/^[0-9a-f]{64}$/.test(network)) {
			return new Response('Bad request', { status: 400 });
		}
		if (url.pathname === '/api/checkpoint') return answerCheckpoint(network, env);
		// Every network gets its own room, so test networks never meet
		const room = env.ROOMS.getByName(network);

		if (url.pathname === '/api/map') {
			const places = await room.places();
			return Response.json(places, { headers: { 'Cache-Control': 'no-store' } });
		}
		if (url.pathname === '/api/signal') {
			if (request.headers.get('Upgrade') !== 'websocket') {
				return new Response('Expected a WebSocket', { status: 426 });
			}
			// Apps send no origin. Other websites have no business here
			const origin = request.headers.get('Origin');
			if (origin && URL.parse(origin)?.host !== url.host) {
				return new Response('Forbidden', { status: 403 });
			}
			const key = household(request.headers.get('CF-Connecting-IP'));
			const { success } = await env.CONNECTS.limit({ key });
			if (!success) return new Response('Too many requests', { status: 429 });
			return room.fetch(request);
		}
		return new Response('Not found', { status: 404 });
	}
} satisfies ExportedHandler<Env & Sources>;
