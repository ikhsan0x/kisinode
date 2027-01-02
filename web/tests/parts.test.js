import { expect, test } from 'bun:test';
import { choose } from './parts.js';

const seconds = { a: 50, b: 10, c: 110, d: 40, e: 30 };
const names = Object.keys(seconds);

test('runs everything, or one part', () => {
	expect(choose(seconds)).toEqual(names);
	expect(choose(seconds, '')).toEqual(names);
	expect(choose(seconds, 'd')).toEqual(['d']);
	expect(() => choose(seconds, 'typo')).toThrow('no part typo');
});

test('every part is in exactly one share', () => {
	for (const of of [1, 2, 3, 5, 8]) {
		const shares = Array.from({ length: of }, (_, n) => choose(seconds, `${n + 1}/${of}`));
		expect(shares.flat().toSorted()).toEqual(names);
	}
	expect(choose(seconds, '1/2')).toEqual(['b', 'c']);
	for (const wrong of ['0/2', '3/2', '1/0']) expect(() => choose(seconds, wrong)).toThrow();
});
