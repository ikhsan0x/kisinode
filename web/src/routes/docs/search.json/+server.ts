import { json } from '@sveltejs/kit';
import { searchIndex } from '#lib/server/docs/site.ts';

export const prerender = true;
export const GET = () => json(searchIndex('en'));
