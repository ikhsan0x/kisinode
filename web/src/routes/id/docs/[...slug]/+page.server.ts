import { error } from '@sveltejs/kit';
import { entries as all, page } from '#lib/server/docs/site.ts';
import type { EntryGenerator, PageServerLoad } from './$types';

export const entries: EntryGenerator = () => all('id').map(({ slug }) => ({ slug }));

export const load: PageServerLoad = ({ params }) => {
	const found = page('id', params.slug);
	if (!found) error(404);
	return { page: found };
};
