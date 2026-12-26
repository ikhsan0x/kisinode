import { describe, expect, test } from 'bun:test';
import { decodeFunctionData, keccak256 } from 'viem';
import {
	NAMES_ABI,
	RESERVED,
	callData,
	commitmentOf,
	isName,
	isReserved,
	labelIn,
	labelOf,
	priceOf,
	wordOf
} from './names';

const KISI = 10n ** 18n;
const owner = `0x${'11'.repeat(20)}` as const;
const secret = `0x${'07'.repeat(32)}` as const;

/** The same forms as in `names_have_the_form_that_wallets_expect` of core/tests/services.rs. */
const GOOD = ['abc', 'abcd', 'budiman', 'a1-b', '007', 'x'.repeat(32)];
const BAD = ['', 'ab', 'x'.repeat(33), '-abc', 'abc-', 'ab--c', 'ab c', 'büdi', 'budi.eth', 'ab_c'];

describe('the form of a name', () => {
	test('is as the contract takes it', () => {
		for (const name of GOOD) expect(labelOf(name)).toEqual({ label: name, problem: undefined });
		for (const name of BAD) expect(labelOf(name).problem).toBeDefined();
	});

	test('takes capital letters and the suffix', () => {
		expect(labelOf('  Budi.KISI ')).toEqual({ label: 'budi', problem: undefined });
		expect(isName('budi.kisi')).toBe(true);
		expect(isName('budi')).toBe(false);
		expect(isName('kisi7Kdw')).toBe(false);
	});

	test('tells what is wrong', () => {
		expect(labelOf('ab').problem).toBe('name_short');
		expect(labelOf('x'.repeat(33)).problem).toBe('name_long');
		expect(labelOf('a..b').problem).toBe('name_letters');
		expect(labelOf('ab--c').problem).toBe('name_hyphen');
	});

	test('knows the names that nobody can have', () => {
		expect(RESERVED).toHaveLength(21);
		expect(isReserved('faucet')).toBe(true);
		expect(isReserved('budiman')).toBe(false);
	});
});

describe('the calls of the contract', () => {
	test('cost what the contract asks', () => {
		expect(priceOf('abc', 1)).toBe(500n * KISI);
		expect(priceOf('abcd', 2)).toBe(200n * KISI);
		expect(priceOf('budiman', 1)).toBe(5n * KISI);
		expect(priceOf('x'.repeat(32), 10)).toBe(50n * KISI);
	});

	test('carry the name as a word of 32 bytes', () => {
		expect(wordOf('abc')).toBe(`0x616263${'0'.repeat(58)}`);
		expect(labelIn(wordOf('budiman'))).toBe('budiman');
		const input = callData('register', [wordOf('budiman'), owner, 1, secret]);
		const { functionName, args } = decodeFunctionData({ abi: NAMES_ABI, data: input });
		expect(functionName).toBe('register');
		expect(args).toEqual([wordOf('budiman'), owner, 1, secret]);
	});

	test('commit to name, owner and secret', () => {
		// keccak256(abi.encode(name, owner, secret)), as in the contract
		const word = wordOf('budiman').slice(2);
		const packed = `0x${word}${'0'.repeat(24)}${owner.slice(2)}${secret.slice(2)}` as const;
		expect(commitmentOf('budiman', owner, secret)).toBe(keccak256(packed));
	});
});
