import type { Handle } from '@sveltejs/kit/hooks';

/** Runs only while the pages are built. Search engines look for the language there. */
export const handle: Handle = ({ event, resolve }) => {
	const isIndonesian = /^\/id(\/|$)/.test(event.url.pathname);
	return resolve(event, {
		transformPageChunk: ({ html }) =>
			isIndonesian ? html.replace('<html lang="en">', '<html lang="id">') : html
	});
};
