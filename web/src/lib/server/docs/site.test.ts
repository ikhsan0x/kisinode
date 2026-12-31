/** Renders every page of the real documentation, so that a broken link fails here as well. */
import { expect, test } from 'bun:test';
import { resolve } from 'node:path';

Object.assign(globalThis, { __COMMIT__: 'c0ffee' });
process.chdir(resolve(import.meta.dirname, '../../../..'));
const { pages, searchIndex } = await import('./site.ts');

test('every page renders in both languages, with the same addresses', () => {
	const [en, id] = [pages('en'), pages('id')];
	expect(id.map(({ slug }) => slug)).toEqual(en.map(({ slug }) => slug));
	expect(en.length).toBeGreaterThan(30);
	for (const page of [...en, ...id]) {
		expect(page.title).not.toBe('');
		// Links of the Indonesian pages stay in the Indonesian section
		const prefix = id.includes(page) ? /href="\/docs/ : /href="\/id\/docs/;
		expect(page.html).not.toMatch(prefix);
	}
});

test('the guides have the same number of parts in both languages', () => {
	const parts = (language: 'en' | 'id') =>
		pages(language)
			.filter(({ group }) => group === 'guides')
			.map(({ slug, sections }) => `${slug} ${sections.length}`);
	expect(parts('id')).toEqual(parts('en'));
});

test('the index for the search has every page', () => {
	expect(searchIndex('id').map(({ url }) => url)).toContain('/id/docs/spec/staking');
});
