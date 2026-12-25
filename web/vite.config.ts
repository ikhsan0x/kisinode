import { execFileSync } from 'node:child_process';
import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

/** For links to the source code of exactly this version. */
function commit(): string {
	try {
		return execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim();
	} catch {
		// Not a clone of the repository, but a download
		return 'HEAD';
	}
}

export default defineConfig({
	define: { __COMMIT__: JSON.stringify(commit()) },
	plugins: [
		sveltekit({
			compilerOptions: {
				// Force runes mode for our own code
				runes: ({ filename }) =>
					filename.split(/[/\\]/).includes('node_modules') ? undefined : true
			},
			// Every page is prerendered. The fallback only serves unknown URLs
			adapter: adapter({ fallback: '404.html' }),
			// A wallet must not run or contact anything that was not meant to be here
			csp: {
				mode: 'hash',
				directives: {
					'default-src': ['none'],
					'script-src': ['self', 'wasm-unsafe-eval'],
					'worker-src': ['self'],
					// Svelte sets sizes and positions through style attributes
					'style-src': ['self', 'unsafe-inline'],
					'font-src': ['self'],
					'img-src': ['self', 'data:'],
					'media-src': ['self', 'blob:'],
					'manifest-src': ['self'],
					// Any node may be a peer, but only encrypted, or on this computer
					'connect-src': ['self', 'https://rpc.kevincode.space', 'https://kisiscan.kevincode.space', 'wss:', 'ws://localhost:*', 'ws://127.0.0.1:*'],
					'base-uri': ['none'],
					'form-action': ['none']
				}
			}
		})
	],
	worker: { format: 'es' }
});
