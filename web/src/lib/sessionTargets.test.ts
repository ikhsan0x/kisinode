import { describe, expect, test } from 'bun:test';
import { toFunctionSelector } from 'viem';
import { Refused, isCounted, limitOf, ownFunctions, readTargets } from './sessionTargets';

const selector = (signature: string) => toFunctionSelector(signature).slice(2);
const COUNTED = [
	'function transfer(address,uint256)',
	'function transferFrom(address,address,uint256)',
	'function approve(address,uint256)',
	'function increaseAllowance(address,uint256)'
].map(selector);

describe('the token limit of a session', () => {
	test('covers exactly what the network counts', async () => {
		const core = await Bun.file(new URL('../../../core/src/session.rs', import.meta.url)).text();
		const constants = [...core.matchAll(/^const [A-Z_]+: \[u8; 4\] = \[([^\]]*)\];/gm)];
		const theirs = constants.map(([, bytes]) =>
			bytes
				.split(',')
				.map((byte) => Number(byte).toString(16).padStart(2, '0'))
				.join('')
		);
		expect(theirs.sort()).toEqual([...COUNTED].sort());
		for (const name of theirs) expect(isCounted(name)).toBe(true);
	});

	test('does not cover other functions', () => {
		for (const name of [
			'function setApprovalForAll(address,bool)',
			'function safeTransferFrom(address,address,uint256)',
			'function burn(uint256)',
			'function withdraw(uint256)'
		]) {
			expect(isCounted(selector(name))).toBe(false);
		}
	});

	test('is the one of the first entry that names the function', () => {
		const targets = [
			{ contract: 'a', functions: ['01', '02'], tokens: null },
			{ contract: 'b', functions: ['01'], tokens: '0x0' },
			{ contract: 'a', functions: ['02', '03'], tokens: '0x0' }
		];
		expect(ownFunctions(targets, 0)).toEqual(['01', '02']);
		expect(ownFunctions(targets, 1)).toEqual(['01']);
		expect(ownFunctions(targets, 2)).toEqual(['03']);
	});

	test('is not promised for what it does not cover', () => {
		const [transfer, approveAll] = [COUNTED[0], selector('function setApprovalForAll(address,bool)')];
		const of = (functions: string[], tokens: string | null) =>
			limitOf([{ contract: 'a', functions, tokens }], 0, () => true);
		expect(of([transfer, approveAll], '0x0')).toEqual({ all: false, limit: '0x0', uncounted: [approveAll] });
		expect(of([approveAll], '0x0')).toEqual({ all: false, limit: null, uncounted: [approveAll] });
		expect(of([transfer], null)).toEqual({ all: true, limit: null, uncounted: [] });
		// A name such as `multicall` says nothing about tokens
		const other = [{ contract: 'a', functions: [approveAll], tokens: null }];
		expect(limitOf(other, 0, () => false).all).toBe(false);
		expect(limitOf(other, 0, () => false, true).all).toBe(true);
		const twice = [
			{ contract: 'a', functions: [transfer], tokens: null },
			{ contract: 'a', functions: [transfer], tokens: '0x0' }
		];
		expect(limitOf(twice, 1, () => true)).toEqual({ all: false, limit: null, uncounted: [] });
	});
});

describe('the targets of a website', () => {
	const toKisi = async (address: string) => address.toLowerCase();
	const read = (tokens: unknown, name = '0xA9059CBB') =>
		readTargets([{ contract: 'A', functions: [name], tokens }], toKisi);

	test('are read in one spelling', async () => {
		expect(await read('0x0A')).toEqual([{ contract: 'a', functions: ['a9059cbb'], tokens: '0x0a' }]);
		expect((await read(undefined))[0].tokens).toBe(null);
		expect((await read(null, 'a9059cbb'))[0].functions).toEqual(['a9059cbb']);
	});

	test('name each contract once', () => {
		const target = (contract: string) => ({ contract, functions: [], tokens: null });
		expect(readTargets([target('a'), target('b')], toKisi)).resolves.toHaveLength(2);
		// Also if it is written in two ways
		expect(readTargets([target('a'), target('A')], toKisi)).rejects.toThrow(Refused);
	});

	test('are refused if they could be read in two ways', () => {
		// The transaction reads 10 as 16, and a screen would show 10
		expect(read('10')).rejects.toThrow();
		expect(read(10)).rejects.toThrow();
		expect(read('0x')).rejects.toThrow();
		expect(read(null, '0x0xa9059cbb')).rejects.toThrow();
	});
});
