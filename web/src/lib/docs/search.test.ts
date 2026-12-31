import { expect, test } from 'bun:test';
import { fold, prepare, search } from './search.ts';

const index = prepare([
	{
		url: '/docs/staking',
		title: 'Delegate stake',
		sections: [
			['', '', 'You can delegate your KISI.'],
			['the-5-penalty', 'The 5% penalty', 'A validator that cheats loses stake.']
		]
	},
	{ url: '/docs/wallet', title: 'Wallet', sections: [['', '', 'A café keeps no words. Penalty of nothing.']] }
]);
const urls = (query: string) => search(index, query).map(({ url }) => url);

test('accents and capitals do not matter', () => {
	expect(fold('Café É').folded).toBe('cafe e');
	expect(urls('CAFE')).toEqual(['/docs/wallet']);
	expect(urls('cafÉ')).toEqual(['/docs/wallet']);
});

test('a heading counts more than the text, and the result names the section', () => {
	const [first] = search(index, 'penalty');
	expect(first.url).toBe('/docs/staking#the-5-penalty');
	expect(first.heading).toBe('The 5% penalty');
});

test('every word has to be there', () => {
	expect(urls('validator stake')).toEqual(['/docs/staking#the-5-penalty']);
	expect(urls('validator nothing')).toEqual([]);
	expect(urls('  ')).toEqual([]);
});

test('a title alone leads to the top of its page', () => {
	expect(urls('delegate')).toEqual(['/docs/staking']);
});

test('the words are marked in the text, also behind accents', () => {
	const [{ snippet }] = search(index, 'cafe');
	expect(snippet.filter(({ hit }) => hit).map(({ text }) => text)).toEqual(['café']);
});
