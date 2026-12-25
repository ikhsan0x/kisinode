/**
 * What Cloudflare does around the Worker, for running it on this computer: serves
 * the files, knows where a visitor is, and limits nobody. See scripts/serve.ts.
 */
import worker from './index';
import type { Sources } from './checkpoint';
import type { Env } from './room';

export { Room } from './room';

interface LocalEnv extends Env, Sources {
	FILES: Fetcher;
}

const TYPES: Record<string, string> = {
	css: 'text/css',
	html: 'text/html; charset=utf-8',
	js: 'text/javascript',
	json: 'application/json',
	png: 'image/png',
	svg: 'image/svg+xml',
	wasm: 'application/wasm',
	webmanifest: 'application/manifest+json',
	woff2: 'font/woff2'
};

const HERE = { city: 'Bandung', country: 'ID', latitude: '-6.92', longitude: '107.61' };

async function file(env: LocalEnv, path: string): Promise<Response> {
	const type = TYPES[path.split('.').pop() ?? ''] ?? 'application/octet-stream';
	const found = await env.FILES.fetch(`http://files${path}`);
	return new Response(found.body, { status: found.status, headers: { 'Content-Type': type } });
}

/** Lines of `static/_redirects`: old path, new path, status. */
async function redirect(env: LocalEnv, url: URL): Promise<Response | undefined> {
	const rules = (await (await env.FILES.fetch('http://files/_redirects')).text()).split('\n');
	const rule = rules.map((line) => line.split(' ')).find(([from]) => from === url.pathname);
	return rule && Response.redirect(new URL(rule[1] + url.search, url).href, Number(rule[2]));
}

export default {
	async fetch(request, env): Promise<Response> {
		const url = new URL(request.url);
		const { pathname } = url;
		if (pathname.startsWith('/api/')) {
			const limiter = { limit: async () => ({ success: true }) };
			const located = new Request(request, { cf: HERE as IncomingRequestCfProperties });
			return worker.fetch(located, { ...env, CONNECTS: limiter });
		}
		// The same address without the slash, as Cloudflare does it
		if (pathname.length > 1 && pathname.endsWith('/')) {
			return Response.redirect(new URL(pathname.slice(0, -1), request.url).href, 307);
		}
		const moved = await redirect(env, url);
		if (moved) return moved;
		const path = pathname === '/' ? '/index' : pathname;
		const response = await file(env, path.includes('.') ? path : `${path}.html`);
		if (response.ok) return response;
		return new Response((await file(env, '/404.html')).body, {
			status: 404,
			headers: { 'Content-Type': TYPES.html }
		});
	}
} satisfies ExportedHandler<LocalEnv>;
