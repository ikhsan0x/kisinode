import { beforeEach, describe, expect, test } from 'bun:test';
import { encodeAbiParameters, encodeErrorResult, encodeEventTopics, parseAbi } from 'viem';
import { address, fakeNode, freshSettings, hexAddress } from '../../scripts/fake-node';
import {
	BadValue,
	TOKEN,
	encodeCall,
	encodeCreate,
	explainCall,
	explainLog,
	explainRefusal,
	functionsOf,
	isRead,
	movesTokens,
	parseValues,
	readAbi,
	readCompiled,
	readInput,
	selectorOf,
	signatureOf,
	wordsOf,
	type AbiFunction
} from './abi';
import { kisiscan } from './kisiscan.svelte';
import { KISI_NAMES } from './system';

const game = address('a');
const item = (line: string) => functionsOf(readAbi(line)!)[0] as AbiFunction;

beforeEach(() => {
	freshSettings();
	fakeNode();
	kisiscan.ask = (async () => {}) as unknown as typeof kisiscan.ask;
});

describe('compiled code', () => {
	test('can come from any of the usual compilers', () => {
		const abi = TOKEN.abi;
		for (const file of [
			{ abi, bytecode: '0xabcd' },
			{ abi, bytecode: { object: '0xabcd' } },
			{ abi, evm: { bytecode: { object: 'abcd' } } }
		]) {
			expect(readCompiled(JSON.stringify(file))).toEqual({ abi, bytecode: '0xabcd' });
		}
		expect(readCompiled(' 0xabcd\n')).toEqual({ bytecode: '0xabcd' });
	});

	test('is not anything else', () => {
		for (const text of ['', 'abc', '{}', '{"bytecode":"0x"}', 'hello']) expect(readCompiled(text)).toBeNull();
		expect(readAbi('not an interface')).toBeNull();
		expect(readAbi('')).toBeNull();
	});

	test('has an interface that every page can work with', () => {
		const [move] = functionsOf(readAbi('function move(uint256 a)')!);
		const text = (item: unknown) => JSON.stringify([move, item]);
		expect(readAbi(text({ type: 'fallback' }))).toHaveLength(2);
		for (const item of [
			null,
			5,
			{},
			{ type: 'function' },
			{ type: 'function', name: 'x', inputs: {}, outputs: [] },
			{ type: 'function', name: 'x', inputs: [null], outputs: [] },
			{ type: 'function', name: 'x', inputs: [], outputs: 'x' },
			{ type: 'function', name: 'x', inputs: [{ name: 'a', type: 'tuple' }], outputs: [] },
			{ type: 'event', name: 'x' },
			{ type: 'event', name: 5, inputs: [] }
		]) {
			expect(readAbi(text(item))).toBeNull();
		}
	});

	test('comes before the arguments of the constructor', () => {
		const code = encodeCreate(TOKEN, ['Kopi', 'KOPI', 5n]);
		expect(code.startsWith(TOKEN.bytecode)).toBe(true);
		expect(code.length).toBeGreaterThan(TOKEN.bytecode.length);
	});
});

describe('what people type', () => {
	const values = (types: string, ...texts: string[]) => parseValues(item(`function f(${types})`).inputs, texts);

	test('becomes the value of its type', async () => {
		expect(await values('address a, uint256 b, int8 c, bool d, string e, bytes f', address('b'), ' 12 ', '-3', 'true', 'x y', '0xAB')).toEqual([
			hexAddress('b'), 12n, -3n, true, 'x y', '0xAB'
		]);
		expect(await values('uint256[] a', '[1, "340282366920938463463374607431768211456"]')).toEqual([[1n, 2n ** 128n]]);
		expect(await values('(address to, uint256 amount)[] a', `[{"to": "${address('b')}", "amount": 5}]`)).toEqual([
			[{ to: hexAddress('b'), amount: 5n }]
		]);
	});

	test('is refused if it is not exactly that', async () => {
		for (const [type, text] of [
			['uint256', '1.5'],
			['uint256', ''],
			['uint256', '1e18'],
			['bool', 'yes'],
			['bytes', '0xabc'],
			['bytes', 'abcd'],
			['uint256[]', '5'],
			['uint256[2]', '[1]'],
			['(uint256 a)', '5']
		]) {
			expect(values(`${type} x`, text)).rejects.toBeInstanceOf(BadValue);
		}
	});

	test('is refused if a part of it would be left out', async () => {
		const pay = item('function pay((address to, uint256 amount) p)');
		const [to, amount] = [hexAddress('2'), '5'];
		expect(await parseValues(pay.inputs, [JSON.stringify({ to, amount })])).toHaveLength(1);
		expect(await parseValues(pay.inputs, [JSON.stringify([to, amount])])).toHaveLength(1);
		for (const value of [{ to, amount, limit: '1' }, [to, amount, '1']]) {
			await expect(parseValues(pay.inputs, [JSON.stringify(value)])).rejects.toThrow(BadValue);
		}
	});

	test('is refused if JavaScript has rounded it', () => {
		expect(values('uint256[] x', '[9007199254740993]')).rejects.toBeInstanceOf(BadValue);
	});

	test('leads to a call that says the same again', async () => {
		const transfer = item('function transfer(address to, uint256 value)');
		const input = encodeCall(transfer, await parseValues(transfer.inputs, [address('b'), '7'])).slice(2);
		expect(await readInput(transfer, input)).toEqual([
			{ name: 'to', type: 'address', text: address('b') },
			{ name: 'value', type: 'uint256', text: '7' }
		]);
		expect(wordsOf(input)).toEqual(['b'.repeat(40).padStart(64, '0'), '7'.padStart(64, '0')]);
		expect(await readInput(transfer, input.slice(0, 20))).toBeNull();
	});
});

describe('the name of a function', () => {
	const approve = item('function approve(address spender, uint256 value)');
	const input = encodeCall(approve, [hexAddress('b'), 5n]).slice(2);

	test('is only a guess for contracts that nobody knows', async () => {
		expect(await explainCall(game, input)).toMatchObject({ item: { name: 'approve' }, namedBy: 'guessed' });
		expect(await explainCall(game, 'deadbeef')).toBeNull();
		const loud = await explainCall(game, input.toUpperCase());
		expect(loud).toEqual(await explainCall(game, input));
	});

	test('comes from what the user has saved, if there is that', async () => {
		const abi = parseAbi(['function approve(address thief, uint256 everything)']);
		freshSettings({ contracts: [{ address: game, name: 'Game', abi }] });
		const call = await explainCall(game, input);
		expect(call).toMatchObject({ namedBy: 'saved' });
		expect(call!.args.map(({ name }) => name)).toEqual(['thief', 'everything']);
	});

	test('of contracts of the network cannot be replaced by anybody', async () => {
		const abi = parseAbi(['function commit(bytes32 harmless)']);
		freshSettings({ contracts: [{ address: KISI_NAMES, name: 'Fake', abi }] });
		const commit = encodeCall(item('function commit(bytes32 x)'), [`0x${'1'.repeat(64)}`]).slice(2);
		const call = await explainCall(KISI_NAMES, commit);
		expect(call!.namedBy).toBe('system');
		expect(call!.args[0].name).not.toBe('harmless');
	});

	test('tells what may cost tokens', () => {
		const selector = (line: string) => selectorOf(item(line)).slice(2);
		for (const line of [
			'function transfer(address a, uint256 b)',
			'function transferFrom(address a, address b, uint256 c)',
			'function approve(address a, uint256 b)',
			'function increaseAllowance(address a, uint256 b)',
			'function setApprovalForAll(address a, bool b)',
			'function safeTransferFrom(address a, address b, uint256 c)',
			'function safeBatchTransferFrom(address a, address b, uint256[] c, uint256[] d, bytes e)'
		]) {
			expect(movesTokens(selector(line))).toBe(true);
		}
		expect(movesTokens(selector('function transferOwnership(address a)'))).toBe(false);
		expect(movesTokens(selector('function play(uint256 a)'))).toBe(false);
	});

	test('shows its parameters, and whether it only reads', () => {
		expect(signatureOf(approve)).toBe('approve(address spender, uint256 value)');
		expect(isRead(item('function a() view returns (uint256)'))).toBe(true);
		expect(isRead(item('function a() payable'))).toBe(false);
	});
});

test('a refusal says as much as the contract does', async () => {
	expect(await explainRefusal({ reason: 'too late', output: '' })).toContain('too late');
	const abi = parseAbi(['error Locked(address by, uint256 until)']);
	const output = encodeErrorResult({ abi, errorName: 'Locked', args: [hexAddress('b'), 9n] }).slice(2);
	expect(await explainRefusal({ reason: null, output }, abi)).toContain(`Locked(by: ${address('b')}, until: 9)`);
	const silent = await explainRefusal({ reason: null, output: '' });
	expect(await explainRefusal({ reason: null, output: 'deadbeef' })).toBe(silent);
});

test('events of tokens have names', async () => {
	const args = { from: hexAddress('b'), to: hexAddress('c') };
	const topics = encodeEventTopics({ abi: TOKEN.abi, eventName: 'Transfer', args } as any) as string[];
	const data = encodeAbiParameters([{ type: 'uint256' }], [5n]).slice(2);
	const log = { address: game, topics: topics.map((topic) => topic.slice(2)), data };
	const found = await explainLog(log);
	expect(found?.name).toBe('Transfer');
	expect(found?.args.map(({ text }) => text)).toEqual([address('b'), address('c'), '5']);
	expect(await explainLog({ ...log, topics: ['1'.repeat(64)] })).toBeNull();
});
