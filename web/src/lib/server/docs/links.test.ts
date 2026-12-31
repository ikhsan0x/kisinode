import { describe, expect, test } from 'bun:test';
import { resolveLink, type World } from './links.ts';

const world: World = {
	site: 'https://kisinode.kevincode.space',
	page: (file) =>
		({ 'docs/STAKING.md': '/docs/spec/staking', 'kips/README.md': '/docs/kips', 'docs/guide/en/wallet.md': '/docs/wallet' })[file],
	kind: (path) =>
		['docs', 'kips'].includes(path)
			? 'directory'
			: ['docs/STAKING.md', 'docs/PLAN.md', 'kips/README.md', 'docs/guide/en/wallet.md', 'core/src/lib.rs'].includes(path)
				? 'file'
				: undefined,
	anchors: () => ['rpc'],
	route: (path) => ['/run-validator', '/app'].includes(path),
	github: (path, directory) => `https://github.example/${directory ? 'tree' : 'blob'}/c0ffee/${path}`
};
const from = 'docs/CONSENSUS.md';
const to = (href: string) => resolveLink(href, from, world);

describe('links between Markdown files', () => {
	test('become links of the website', () => {
		expect(to('STAKING.md')).toBe('/docs/spec/staking');
		expect(to('STAKING.md#rpc')).toBe('/docs/spec/staking#rpc');
		expect(to('../kips/README.md')).toBe('/docs/kips');
		expect(to('../kips/')).toBe('/docs/kips');
		expect(to('guide/en/wallet.md')).toBe('/docs/wallet');
		expect(to('#rpc')).toBe('#rpc');
	});

	test('to other files go to GitHub at the commit', () => {
		expect(to('../core/src/lib.rs')).toBe('https://github.example/blob/c0ffee/core/src/lib.rs');
		expect(to('PLAN.md#rpc')).toBe('https://github.example/blob/c0ffee/docs/PLAN.md#rpc');
		expect(to('../docs')).toBe('https://github.example/tree/c0ffee/docs');
	});

	test('to the website itself stay on it', () => {
		expect(to('https://kisinode.kevincode.space/run-validator')).toBe('/run-validator');
		expect(to('https://kisinode.kevincode.space/app')).toBe('/app');
		expect(to('https://kisiscan.kevincode.space')).toBe('https://kisiscan.kevincode.space');
	});

	test('that lead nowhere stop the build', () => {
		expect(() => to('MISSING.md')).toThrow('no such file');
		expect(() => to('STAKING.md#gone')).toThrow('no heading for #gone');
		expect(() => to('#gone')).toThrow('no heading');
		expect(() => to('PLAN.md#gone')).toThrow('no heading');
		expect(() => to('/nowhere')).toThrow('no such page');
		expect(() => to('https://kisinode.kevincode.space/nowhere')).toThrow('no such page');
		expect(() => to('../../secret')).toThrow('leaves the repository');
		expect(() => to('javascript:alert(1)')).toThrow('only web and mail');
	});
});
