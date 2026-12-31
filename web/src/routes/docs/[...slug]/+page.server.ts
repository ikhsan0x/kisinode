import { error } from '@sveltejs/kit';
import { entries as all, page } from '#lib/server/docs/site.ts';
import type { EntryGenerator, PageServerLoad } from './$types';

export const entries: EntryGenerator = () => all('en').map(({ slug }) => ({ slug }));

export const load: PageServerLoad = ({ params }) => {
	const found = page('en', params.slug);
	if (!found) error(404);
	return { page: found };
};
