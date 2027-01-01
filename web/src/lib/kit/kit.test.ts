import { beforeEach, describe, expect, mock, spyOn, test } from 'bun:test';
import { decodeFunctionData, encodeAbiParameters, encodeErrorResult, encodeEventTopics, encodeFunctionData, encodeFunctionResult, erc20Abi, keccak256, concat, hexToBytes, stringToBytes, type Abi, type Hex } from 'viem';
import { address, fakeNode, freshSettings, hexAddress } from '../../../scripts/fake-node';
import { app } from '../app.svelte';
import { t } from '../i18n/index.svelte';
import type { Call, Status } from '../node/types';
import { rpc, RpcError } from '../rpc';
import { ABIS, cleanText, events, forgetEvents, read } from './contracts';
import * as proofs from './proofs';
import { forgetIssued, issuedHere, keepIssued } from './issued';
import { linkRows, looksLikeName, readClass } from './issue';
import { linkOf, readLink, readSecret, writeSecret, type Claim } from './proofLink';
import { toCsv } from '../csv';
import { settings } from '../settings.svelte';
import * as shared from './shared';
import * as tokens from './tokens';
import { readAmount, readCount } from './amount';
import { batchesOf, linkProblem, linkToOpen, splitList } from './list';
import { aboutYou, byYou, oneProof } from './lists';
import { canHold, MOST_SHOWN, ownedTokens, tokensIn } from './unique';

const kit = { tokens: hexAddress('a'), wallets: hexAddress('b'), proofs: hexAddress('c') };
const ALL = 2n ** 256n - 1n;
const NOBODY = hexAddress('0');

/** Answers of contracts by the name of the function. */
type Answers = Record<string, unknown | ((...args: any[]) => unknown)>;
function contracts(abi: Abi, answers: Answers): void {
	fakeNode({
		read: (_: string, data: Hex) => {
			const { functionName, args } = decodeFunctionData({ abi, data });
			const answer = answers[functionName];
			if (answer === undefined) throw new Error(`unexpected ${functionName}`);
			const result = typeof answer === 'function' ? answer(...(args ?? [])) : answer;
			return { success: true, output: encodeFunctionResult({ abi, functionName, result } as any).slice(2) };
		}
	});
}
/** What a server claims that has happened. */
function server(abi: Abi, eventName: string, all: { indexed: object; data: [string, unknown][] }[], newest = 5) {
	return spyOn(rpc, 'ask').mockImplementation((async (method: string, filter: any) => {
		if (method === 'eth_blockNumber') return `0x${newest.toString(16)}`;
		return all.map(({ indexed, data }) => ({
			address: filter.address,
			topics: encodeEventTopics({ abi, eventName, args: indexed } as any),
			data: encodeAbiParameters(data.map(([type]) => (type === 'calls' ? CALLS : { type })) as any, data.map(([, value]) => value) as any),
			transactionHash: '0x01',
			blockNumber: filter.fromBlock
		}));
	}) as any);
}
const CALLS = { type: 'tuple[]', components: [{ type: 'address' }, { type: 'uint256' }, { type: 'bytes' }] };
const decode = (abi: Abi, { input }: Call) => decodeFunctionData({ abi, data: input as Hex });

beforeEach(() => {
	freshSettings();
	forgetEvents();
	fakeNode();
	Object.defineProperty(app, 'kit', { value: kit, configurable: true });
	app.status = { syncing: false } as Status;
	app.now = 1_800_000_000;
});

describe('asking a contract', () => {
	test('shows the names of strangers without tricks', () => {
		expect(cleanText('Ijazah\u202e\u200b 2027\n\u2028 ', 40)).toBe('Ijazah 2027');
		expect(cleanText('🎓'.repeat(50), 40)).toBe(`${'🎓'.repeat(40)}…`);
	});

	test('tells why it refuses', async () => {
		const output = encodeErrorResult({ abi: ABIS.SharedWallet, errorName: 'BadThreshold' }).slice(2);
		fakeNode({ read: () => ({ success: false, output }) });
		expect(read(address('b'), ABIS.SharedWallet, 'owners')).rejects.toThrow('BadThreshold');
	});

	test('never takes silence for an answer', async () => {
		fakeNode({ read: () => ({ success: true, output: '' }) });
		expect(read(address('b'), ABIS.SharedWallet, 'owners')).rejects.toThrow(t().errors.unexpected);
	});
});

describe('a new token', () => {
	const fixed = { name: 'Kopi Susu', symbol: 'KOPI', decimals: 2, supply: '100' };
	const open = { ...fixed, owner: address('2'), cap: '500.25' };

	test('is complete, or the form says what is missing', () => {
		expect(tokens.problemsOf(fixed)).toEqual([]);
		expect(tokens.problemsOf(open)).toEqual([]);
		expect(tokens.problemsOf({ ...open, supply: '0', cap: undefined })).toEqual([]);
		const all = { ...fixed, name: ' ', symbol: '', supply: '0' };
		expect(tokens.problemsOf(all)).toEqual(['name', 'symbol', 'supply']);
		// Characters can have more than one byte
		expect(tokens.problemsOf({ ...fixed, name: 'é'.repeat(32) })).toEqual([]);
		expect(tokens.problemsOf({ ...fixed, name: 'é'.repeat(33), symbol: 'x'.repeat(17) })).toEqual(['name', 'symbol']);
		for (const decimals of [-1, 19, 1.5]) expect(tokens.problemsOf({ ...fixed, decimals })).toEqual(['decimals']);
		for (const supply of ['1.234', 'x', (ALL + 1n).toString()]) expect(tokens.problemsOf({ ...fixed, supply })).toEqual(['supply']);
		for (const cap of ['99', '0', '1.234']) expect(tokens.problemsOf({ ...open, cap })).toContain('cap');
	});

	test('is made exactly as it was typed', async () => {
		contracts(ABIS.KisiFactory, { tokenAddress: hexAddress('d') });
		const made = async (token: tokens.NewToken) => {
			const planned = await tokens.planToken(token);
			expect(planned.address).toBe(address('d'));
			expect(planned.call.to).toBe(address('a'));
			return decode(ABIS.KisiFactory, planned.call).args as [any, Hex];
		};
		const [config, salt] = await made({ ...open, name: ' Kopi Susu ' });
		expect(config).toEqual({ name: 'Kopi Susu', symbol: 'KOPI', decimals: 2, supply: 10_000n, cap: 50_025n, owner: hexAddress('2') });
		const [again, other] = await made(fixed);
		expect([again.owner, again.cap]).toEqual([NOBODY, 0n]);
		expect(other).not.toBe(salt);
		expect((await made({ ...open, cap: undefined }))[0].cap).toBe(ALL);
	});

	test('comes from the factory only if the factory says so', async () => {
		contracts(ABIS.KisiFactory, { creatorOf: (of: string) => (of.toLowerCase() === hexAddress('d') ? hexAddress('1') : NOBODY) });
		expect(await tokens.isFromFactory(address('d'))).toBe(true);
		expect(await tokens.isFromFactory(address('e'))).toBe(false);
		server(ABIS.KisiFactory, 'TokenCreated', ['d', 'e'].map((digit) => ({
			indexed: { token: hexAddress(digit), creator: hexAddress('1') },
			data: [['string', 'x'], ['string', 'X']]
		})));
		expect(await tokens.ownCreations('token')).toEqual([address('d')]);
	});
});

test('unique tokens go to everybody on the list', () => {
	const one = decode(ABIS.KisiCollection, tokens.mintCall(address('d'), [{ hex: hexAddress('2'), uri: 'a.json' }]));
	expect([one.functionName, ...one.args!]).toEqual(['mint', hexAddress('2'), 'a.json']);
	const list = ['2', '3'].map((digit) => ({ hex: hexAddress(digit), uri: '' }));
	const many = decode(ABIS.KisiCollection, tokens.mintCall(address('d'), list));
	expect([many.functionName, ...many.args!]).toEqual(['mintMany', [hexAddress('2'), hexAddress('3')], ['', '']]);
	const give = tokens.giveCall(address('d'), hexAddress('1'), hexAddress('2'), 7n);
	// The function that asks a receiving contract
	expect(give.input!.slice(0, 10)).toBe('0x42842e0e');
});

describe('a shared wallet', () => {
	const wallet = { address: address('e'), owners: ['1', '2', '3'].map(address), threshold: 2, version: 1 };
	const pay: shared.RawCall[] = [{ to: hexAddress('9'), value: 5n, data: '0x' }];
	const steal: shared.RawCall[] = [{ to: hexAddress('6'), value: 5n, data: '0x' }];

	test('hashes calls like the contract', () => {
		// From `hashOf` of a shared wallet on the public network
		const calls: shared.RawCall[] = [
			{ to: `0x${'22'.repeat(20)}`, value: 5n, data: '0x' },
			{ to: `0x${'33'.repeat(20)}`, value: 0n, data: '0xa9059cbb01' }
		];
		expect(shared.hashOf(calls)).toBe('0x54197d0953a13ee0c60934d39bf5239cde558f76defeff04a4b5bd8e73b71dc6');
	});

	test('counts only if the factory has made it', async () => {
		const answers = { isWallet: false, owners: [hexAddress('1')], threshold: 1, version: 1 };
		const abi = [...ABIS.SharedWallet, ...ABIS.SharedWalletFactory] as Abi;
		contracts(abi, answers);
		expect(await shared.walletAt(address('e'))).toBeNull();
		contracts(abi, { ...answers, isWallet: true });
		expect(await shared.walletAt(address('e'))).toEqual({ ...wallet, owners: [address('1')], threshold: 1 });
	});

	test('is found if one still belongs to it', async () => {
		const abi = [...ABIS.SharedWallet, ...ABIS.SharedWalletFactory] as Abi;
		let owners = [hexAddress('1'), hexAddress('2')];
		contracts(abi, { isWallet: true, owners: () => owners, threshold: 2, version: 1 });
		const made = (digit: string, people: Hex[]) => ({
			indexed: { wallet: hexAddress(digit) },
			data: [['address[]', people], ['uint8', 1]] as [string, unknown][]
		});
		const ask = server(ABIS.SharedWalletFactory, 'WalletCreated', [made('d', [hexAddress('2')]), made('e', owners)]);
		const found = async (known?: string[]) => (await shared.ownWallets(known)).map((wallet) => wallet.address);
		expect(await found()).toEqual([address('e')]);
		// The device remembers what the server does not say
		expect(await found([address('f'), address('e')])).toEqual([address('e'), address('f')]);
		forgetEvents();
		ask.mockRejectedValue(new Error('offline'));
		expect(await found([address('f')])).toEqual([address('f')]);
		owners = [hexAddress('2')];
		expect(await found([address('f')])).toEqual([]);
	});

	test('is not searched for among hundreds that strangers have made', async () => {
		const abi = [...ABIS.SharedWallet, ...ABIS.SharedWalletFactory] as Abi;
		const own = [hexAddress('1'), hexAddress('2')];
		const isWallet = mock(() => true);
		contracts(abi, { isWallet, owners: own, threshold: 2, version: 1 });
		const made = (wallet: string, people: Hex[]) => ({
			indexed: { wallet },
			data: [['address[]', people], ['uint8', 1]] as [string, unknown][]
		});
		const many = Array.from({ length: 300 }, (_, i) => made(`0x${(i + 1).toString(16).padStart(40, '0')}`, own));
		// The oldest of all, but with somebody whom the user knows
		server(ABIS.SharedWalletFactory, 'WalletCreated', [made(hexAddress('e'), [...own, hexAddress('3')]), ...many]);
		settings.stored.contacts = [{ name: 'Dewi', address: address('3') }];
		const found = (await shared.ownWallets([address('f')])).map((wallet) => wallet.address);
		expect(found).toContain(address('e'));
		expect(found).toContain(address('f'));
		expect(isWallet.mock.calls.length).toBeLessThan(25);
	});

	const proposal = (state: number, calls: shared.RawCall[]) => ({
		proposals: 1n,
		proposal: [state, shared.hashOf(calls), 1_800_000_060, 2n],
		hasApproved: (_: bigint, owner: string) => owner.toLowerCase() !== hexAddress('2')
	});
	const claim = (calls: shared.RawCall[]) => ({
		indexed: { id: 1n, owner: hexAddress('3') },
		data: [['bytes32', shared.hashOf(pay)], ['uint40', 1], ['calls', calls.map(({ to, value, data }) => [to, value, data])]] as [string, unknown][]
	});

	test('shows what really happens, and nothing that a server has made up', async () => {
		contracts(ABIS.SharedWallet, proposal(1, pay));
		server(ABIS.SharedWallet, 'Proposed', [claim(steal), claim(pay)]);
		expect(await shared.proposalsOf(wallet)).toEqual([
			{ id: 1n, state: 'open', by: address('3'), deadline: 1_800_000_060, approved: [address('1'), address('3')], calls: pay }
		]);
		forgetEvents();
		server(ABIS.SharedWallet, 'Proposed', [claim(steal)]);
		expect((await shared.proposalsOf(wallet))[0]).toMatchObject({ by: '', calls: null });
	});

	test('tells nobody that they have agreed once the owners are others', async () => {
		contracts(ABIS.SharedWallet, proposal(6, pay));
		server(ABIS.SharedWallet, 'Proposed', [claim(pay)]);
		expect((await shared.proposalsOf(wallet))[0]).toMatchObject({ state: 'outdated', approved: [] });
	});

	test('names as the one who asks only an owner who has agreed', async () => {
		contracts(ABIS.SharedWallet, proposal(1, pay));
		const other = { ...claim(pay), indexed: { id: 1n, owner: hexAddress('2') } };
		server(ABIS.SharedWallet, 'Proposed', [other]);
		// What happens is known, but the server has made up who asks for it
		expect((await shared.proposalsOf(wallet))[0]).toMatchObject({ by: '', calls: pay });
		forgetEvents();
		server(ABIS.SharedWallet, 'Proposed', [other, claim(pay)]);
		expect((await shared.proposalsOf(wallet))[0].by).toBe(address('3'));
	});

	test('takes only events that it has asked for', async () => {
		const ask = server(ABIS.SharedWallet, 'Proposed', [claim(pay)]);
		const [log] = (await rpc.ask('eth_getLogs', { address: hexAddress('e'), fromBlock: '0x2' } as never)) as any[];
		const look = async (change: object) => {
			forgetEvents();
			ask.mockImplementation((async (method: string) => (method === 'eth_blockNumber' ? '0x5' : [{ ...log, ...change }])) as any);
			const filter = { owner: hexAddress('3') };
			return (await events(hexAddress('e'), ABIS.SharedWallet, 'Proposed', filter)).length;
		};
		expect(await look({})).toBe(1);
		expect(await look({ address: hexAddress('d') })).toBe(0);
		expect(await look({ blockNumber: '0x6' })).toBe(0);
		expect(await look({ topics: [log.topics[0], log.topics[1], `0x${'0'.repeat(24)}${'2'.repeat(40)}`] })).toBe(0);
		const approved = encodeEventTopics({ abi: ABIS.SharedWallet, eventName: 'Approved', args: { id: 1n, owner: hexAddress('3') } } as any);
		expect(await look({ topics: approved, data: '0x' })).toBe(0);
	});

	test('shows its tokens also if strangers have sent many worthless things', async () => {
		const hex = (i: number) => `0x${i.toString(16).padStart(40, '0')}`;
		const real = `kisi${hex(1).slice(2)}`;
		fakeNode({
			tokens: () => [],
			account: (at: string) => ({ token: at === real ? { address: real, name: 'Kopi', symbol: 'KOPI', decimals: 0 } : null }),
			read: () => ({ success: true, output: '5'.padStart(64, '0') })
		});
		const topics = encodeEventTopics({ abi: erc20Abi, eventName: 'Transfer', args: { from: NOBODY, to: hexAddress('e') } });
		const sent = (count: number) =>
			spyOn(rpc, 'ask').mockImplementation((async (method: string) =>
				method === 'eth_blockNumber'
					? '0x5'
					: Array.from({ length: count }, (_, i) => ({ address: hex(i + 1), topics, data: `0x${'1'.padStart(64, '0')}`, blockNumber: '0x1' }))) as any);
		sent(100);
		expect(await shared.holdingsOf(wallet.address)).toMatchObject({ list: [{ amount: '5' }], more: false });
		forgetEvents();
		sent(300);
		expect(await shared.holdingsOf(wallet.address)).toEqual({ list: [], more: true });
	});

	test('asks a server only for blocks that it has not seen yet', async () => {
		const ask = server(ABIS.SharedWallet, 'Proposed', [claim(pay)], 12_000);
		ask.mockClear();
		const look = (age?: number) => events(hexAddress('e'), ABIS.SharedWallet, 'Proposed', {}, age);
		const ranges = () => ask.mock.calls.filter(([method]) => method === 'eth_getLogs').map(([, filter]: any) => [Number(filter.fromBlock), Number(filter.toBlock)]);
		// Two who ask at the same time share the answer
		const [one, two] = await Promise.all([look(), look()]);
		expect([one.length, two.length]).toEqual([2, 2]);
		expect(ranges()).toEqual([[0, 9_999], [10_000, 12_000]]);
		await look(30);
		expect(ranges()).toHaveLength(2);
		await look();
		expect(ranges()).toHaveLength(2);
		ask.mockImplementation((async (method: string) => (method === 'eth_blockNumber' ? '0x2ee5' : [])) as any);
		expect(await look()).toHaveLength(2);
		expect(ranges()[2]).toEqual([12_001, 12_005]);
	});

	test('looks at fewer blocks at once if a server finds too much there', async () => {
		const ask = server(ABIS.SharedWallet, 'Proposed', [claim(pay)], 12_000);
		const answer = ask.getMockImplementation()!;
		const asked: [number, number][] = [];
		// Strangers have filled some blocks, and one of them all alone
		const few = (from: number, to: number) => to < 5_000 || from > 5_010 || (to - from < 3 && !(from <= 5_005 && to >= 5_005));
		ask.mockImplementation((async (method: string, filter: any) => {
			if (method !== 'eth_getLogs') return answer(method);
			const [from, to] = [Number(filter.fromBlock), Number(filter.toBlock)];
			asked.push([from, to]);
			if (!few(from, to)) throw new RpcError(-32_005, 'the request matches too many logs, use a smaller range of blocks');
			return answer(method, filter);
		}) as any);
		const look = () => events(hexAddress('e'), ABIS.SharedWallet, 'Proposed');
		expect((await look()).length).toBeGreaterThan(2);
		const read = asked.filter(([from, to]) => few(from, to));
		const blocks = read.flatMap(([from, to]) => Array.from({ length: to - from + 1 }, (_, i) => from + i));
		expect(blocks).toEqual(Array.from({ length: 12_001 }, (_, i) => i).filter((height) => height !== 5_005));
		expect(asked.length).toBeLessThan(60);

		// Whoever asks too often has to wait, and not ask even more
		forgetEvents();
		asked.length = 0;
		ask.mockImplementation((async (method: string) => {
			if (method !== 'eth_getLogs') return answer(method);
			asked.push([0, 0]);
			throw new RpcError(-32_005, 'rate limit exceeded, try again later');
		}) as any);
		await expect(look()).rejects.toThrow('rate limit');
		expect(asked).toHaveLength(1);
	});

	test('calls it a payment only if nothing else can happen', async () => {
		const token = { address: address('7'), name: 'Kopi', symbol: 'KOPI', decimals: 2 };
		const node = { account: (at: string) => ({ token: at === token.address ? token : null }) };
		fakeNode(node);
		const deed = (call: Partial<shared.RawCall>) => shared.deedOf(wallet.address, { to: hexAddress('9'), value: 0n, data: '0x', ...call });
		expect(await deed({ value: 5n })).toEqual({ kind: 'pay', to: address('9'), amount: '0.000000000000000005', token: null });
		const transfer = await shared.paymentOf(address('9'), '1.5', token);
		expect(transfer.to).toBe(hexAddress('7'));
		expect(await deed(transfer)).toEqual({ kind: 'pay', to: address('9'), amount: '1.5', token });
		// KISI that go along, bytes that are left over, or a contract that is no token
		expect(await deed({ ...transfer, value: 1n })).toMatchObject({ kind: 'other', value: '0.000000000000000001' });
		expect(await deed({ ...transfer, data: `${transfer.data}00` })).toMatchObject({ kind: 'other' });
		expect(await deed({ ...transfer, to: hexAddress('8') })).toMatchObject({ kind: 'other', to: address('8') });
		const approve = encodeFunctionData({ abi: erc20Abi, functionName: 'approve', args: [hexAddress('9'), 5n] });
		expect(await deed({ to: hexAddress('7'), data: approve })).toMatchObject({ kind: 'other', input: approve });
		const change = await shared.ownersCall(wallet.address, [address('1'), address('4')], 2);
		expect(await deed(change)).toEqual({ kind: 'people', owners: [address('1'), address('4')], threshold: 2 });
		// Another shared wallet, which this one would not change
		expect(await deed({ ...change, to: hexAddress('d') })).toMatchObject({ kind: 'other' });
	});

	test('proposes what was typed, for as long as the contract allows', async () => {
		const calls = await shared.toRaw([{ to: address('9'), value: '0.000000000000000005' }]);
		expect(calls).toEqual(pay);
		expect(await shared.fromRaw(calls)).toEqual([{ to: address('9'), value: '0.000000000000000005', input: '0x' }]);
		const until = (days: number) => Number(decode(ABIS.SharedWallet, shared.proposeCall(wallet.address, calls, days)).args![1]);
		expect(until(7)).toBe(app.now + 7 * 86_400);
		for (const days of [90, 400]) {
			expect(until(days)).toBeLessThan(app.now + 90 * 86_400);
			expect(until(days)).toBeGreaterThan(app.now + 89 * 86_400);
		}
		const change = await shared.ownersCall(wallet.address, [address('1'), address('4')], 2);
		expect([change.to, change.value]).toEqual([hexAddress('e'), 0n]);
		const { functionName, args } = decodeFunctionData({ abi: ABIS.SharedWallet, data: change.data });
		expect([functionName, ...args!]).toEqual(['setOwners', [hexAddress('1'), hexAddress('4')], 2]);
	});

	test('is risky if one is enough, or if nobody may be missing', () => {
		expect(shared.riskOf(3, 1)).toBe('one-is-enough');
		expect(shared.riskOf(3, 2)).toBeNull();
		expect(shared.riskOf(3, 3)).toBe('nobody-may-be-missing');
		expect(shared.riskOf(1, 1)).toBe('nobody-may-be-missing');
	});
});

describe('a proof', () => {
	const secret = `0x${'5'.repeat(32)}` as Hex;
	const claim: Claim = { issuer: hexAddress('2'), topic: 'Ijazah SMA 2027', subject: hexAddress('3'), secret, text: 'Budi Santoso' };
	const plain = `0x${new Bun.CryptoHasher('sha256').update('Budi Santoso').digest('hex')}` as Hex;
	const document: Claim = { issuer: claim.issuer, topic: 'Rapor & nilai', secret, print: plain, file: 'rapor #1.pdf' };
	const hashOf = (url: string) => new URL(url).hash;

	test('hides what it is about', () => {
		expect(proofs.digest('Budi Santoso')).toBe(plain);
		expect(proofs.seal(plain, secret)).toBe(keccak256(`0x${plain.slice(2)}${secret.slice(2)}`));
		expect(proofs.seal(plain, proofs.newSecret())).not.toBe(proofs.seal(plain, secret));
		// The same name typed on another device
		expect(proofs.digest(' Jose\u0301 ')).toBe(proofs.digest('Jos\u00e9'));
		expect(proofs.contentOf(claim)).toBe(proofs.contentOf(document));
	});

	test('takes the fingerprint of a large file piece by piece', async () => {
		const bytes = new Uint8Array(9 * 1024 * 1024 + 7).map((_, i) => i);
		const seen: number[] = [];
		const print = await proofs.fileDigest(new Blob([bytes]), (part) => seen.push(part));
		expect(print).toBe(`0x${new Bun.CryptoHasher('sha256').update(bytes).digest('hex')}`);
		expect(seen.length).toBe(3);
		expect(seen.at(-1)).toBe(1);
		const stop = new AbortController();
		stop.abort();
		expect(proofs.fileDigest(new Blob([bytes]), undefined, stop.signal)).rejects.toThrow();
	});

	test('can be checked with a link that no server sees', () => {
		const link = linkOf(claim, 'https://x.test/proof');
		expect(new URL(link).pathname + new URL(link).search).toBe('/proof');
		expect(link).toMatch(/#1[A-Za-z0-9_-]+$/);
		expect(readLink(hashOf(link))).toEqual(claim);
		expect(readLink(hashOf(linkOf(document, 'https://x.test/')))).toEqual(document);
		expect(link.length).toBeLessThan(200);
	});

	test('has the format of kips/kip-18.md', () => {
		// Built by hand, as somebody else would do it
		const text = (value: string) => {
			const bytes = stringToBytes(value);
			return Uint8Array.of(bytes.length >> 8, bytes.length & 255, ...bytes);
		};
		const body = concat([
			Uint8Array.of(1),
			hexToBytes(claim.issuer),
			hexToBytes(secret),
			hexToBytes(claim.subject!),
			text('Ijazah SMA 2027'),
			text('Budi Santoso')
		]);
		const all = concat([body, keccak256(body, 'bytes').slice(0, 4)]);
		expect(linkOf(claim, '')).toBe(`#1${Buffer.from(all).toString('base64url')}`);
	});

	test('is not taken from a damaged link', () => {
		const good = linkOf(claim, '');
		const sealed = (...parts: Uint8Array[]) => {
			const body = concat(parts);
			return `#1${Buffer.from(concat([body, keccak256(body, 'bytes').slice(0, 4)])).toString('base64url')}`;
		};
		const head = (flags: number) => [Uint8Array.of(flags), new Uint8Array(36)];
		const text = (...bytes: number[]) => Uint8Array.of(0, bytes.length, ...bytes);
		expect(readLink(sealed(...head(0), text(65), text(66)))).not.toBeNull();
		const broken = [
			'', '#', '#1', '#2' + good.slice(2), '#i=x&t=y', '#1!!!', '#1A', good.slice(0, -1), good.slice(0, 40),
			`#1${'A'.repeat(100_000)}`,
			// Unknown flag, missing subject, no topic, bytes left over, no UTF-8, too long
			sealed(...head(4), text(65), text(66)),
			sealed(...head(1), text(65)),
			sealed(...head(0), text(32), text(66)),
			sealed(...head(0), text(65), text(66), text()),
			sealed(...head(0), text(65), text(0xff)),
			sealed(...head(0), Uint8Array.of(1, 145), new Uint8Array(401).fill(65), text(66))
		];
		for (const link of broken) expect(readLink(link)).toBeNull();
		// One changed character anywhere
		for (let at = 2; at < good.length - 1; at += 7) {
			const other = good[at] === 'A' ? 'B' : 'A';
			expect(readLink(good.slice(0, at) + other + good.slice(at + 1))).toBeNull();
		}
		expect(() => linkOf({ ...claim, text: 'x'.repeat(4_001) }, '')).toThrow();
	});

	test('has a secret that can be typed', () => {
		for (const value of [`0x${'0'.repeat(32)}`, `0x${'f'.repeat(32)}`, proofs.newSecret()] as Hex[]) {
			const typed = writeSecret(value);
			expect(typed).toHaveLength(22);
			expect(readSecret(` ${typed.slice(0, 11)} ${typed.slice(11)} `)).toBe(value);
		}
		for (const wrong of ['', 'abc', '0'.repeat(22), 'z'.repeat(22)]) expect(readSecret(wrong)).toBeNull();
	});

	const answer = (times: object, isValid = true) =>
		contracts(ABIS.KisiProofs, { proofOf: { issued: 0, expires: 0, revoked: 0, ...times }, isValid });
	const synced = () => (app.status = { syncing: false, peers: 1 } as Status);

	test('has one clear answer', async () => {
		synced();
		answer({});
		expect(await proofs.check(claim)).toEqual({ state: 'unknown' });
		answer({ issued: 7 });
		expect(await proofs.check(claim)).toEqual({ state: 'counts', issued: 7, expires: 0 });
		// The chain says whether it has ended, and not the clock of this device
		answer({ issued: 7, expires: 8 }, true);
		expect((await proofs.check(claim)).state).toBe('counts');
		answer({ issued: 7, expires: 2 ** 39 }, false);
		expect((await proofs.check(claim)).state).toBe('ended');
		answer({ issued: 7, revoked: 9 });
		expect(await proofs.check(claim)).toEqual({ state: 'revoked', issued: 7, revoked: 9 });
		answer({ revoked: 9 });
		expect((await proofs.check(claim)).state).toBe('revoked');
	});

	test('asks for exactly what the link says', async () => {
		synced();
		let asked: readonly unknown[] = [];
		contracts(ABIS.KisiProofs, { proofOf: (...args: unknown[]) => ((asked = args), { issued: 1, expires: 0, revoked: 0 }) });
		await proofs.check(claim);
		const content = proofs.seal(plain, secret);
		expect(asked).toEqual([claim.issuer, keccak256(stringToBytes('Ijazah SMA 2027')), claim.subject, content]);
		await proofs.check(document);
		expect(asked.slice(2)).toEqual([NOBODY, content]);
	});

	test('can be checked without a node and without a wallet', async () => {
		app.status = undefined;
		const output = encodeFunctionResult({ abi: ABIS.KisiProofs, functionName: 'proofOf', result: { issued: 7, expires: 0, revoked: 0 } } as any);
		const ask = spyOn(rpc, 'ask').mockResolvedValue(output);
		expect((await proofs.check(claim, kit.proofs)).state).toBe('counts');
		expect(ask.mock.calls.at(-1)![0]).toBe('eth_call');
		ask.mockRejectedValue(new Error('down'));
		// Never an answer about the proof
		expect(proofs.check(claim, kit.proofs)).rejects.toThrow('down');
		ask.mockResolvedValue('0x');
		expect(proofs.check(claim, kit.proofs)).rejects.toThrow();
		ask.mockRestore();
	});

	test('never takes the word of a server if the wallet has a node', async () => {
		answer({ issued: 7 });
		const node = app.call;
		const ask = spyOn(rpc, 'ask').mockRejectedValue(new Error('asked a server'));
		app.status = { syncing: true, peers: 1 } as Status;
		// It waits for the own node, which has just started
		setTimeout(synced, 300);
		expect((await proofs.check(claim)).state).toBe('counts');
		app.call = (async (method: string, ...args: never[]) => {
			if (method === 'read') throw new Error('busy');
			return (node as any)(method, ...args);
		}) as never;
		await expect(proofs.check(claim)).rejects.toThrow('busy');
		expect(ask).not.toHaveBeenCalled();
		ask.mockRestore();
	});

	describe('in a list', () => {
		const TOPIC = keccak256(stringToBytes('Lulus'));
		const me = hexAddress('1');
		const content = (i: number): Hex => `0x${i.toString(16).padStart(64, '0')}`;
		/** From the oldest to the newest. */
		const issued = (...all: [Hex, number][]) => {
			synced();
			answer({ issued: 7 });
			const made = all.map(([issuer, i]) => ({
				indexed: { issuer, topic: TOPIC, subject: me },
				data: [['bytes32', content(i)], ['uint40', 0], ['string', '']] as [string, unknown][]
			}));
			const mock = server(ABIS.KisiProofs, 'Issued', made);
			const usual = mock.getMockImplementation()!;
			const [described] = encodeEventTopics({ abi: ABIS.KisiProofs, eventName: 'TopicDescribed' } as any);
			mock.mockImplementation((async (method: string, filter: any) => (filter?.topics?.[0] === described ? [] : (usual as any)(method, filter))) as any);
		};
		const school = hexAddress('5');
		const stranger = hexAddress('6');

		test('a copy of a stranger does not take its place', async () => {
			issued([school, 1], [stranger, 1]);
			const { list } = await aboutYou(50);
			expect(list).toHaveLength(2);
			expect(new Set(list.map(({ id }) => id)).size).toBe(2);
			for (const { id, issuer } of list) expect((await oneProof(id))!.issuer).toBe(issuer);
			expect(await oneProof(content(1))).toBeUndefined();
		});

		test('one stranger does not hide the others', async () => {
			issued([school, 1], ...Array.from({ length: 60 }, (_, i): [Hex, number] => [stranger, i + 2]));
			const { list, more } = await aboutYou(50);
			expect([list.length, more]).toEqual([50, true]);
			expect(list.some(({ issuer }) => issuer === school)).toBe(true);
			expect((await aboutYou(100)).more).toBe(false);
		});

		test('what the user has issued is there once', async () => {
			issued([me, 1]);
			expect((await byYou(10)).total).toBe(1);
		});
	});

	test('is issued for a whole class', () => {
		const content = proofs.seal(plain, secret);
		const all = ['2', '3'].map((digit) => ({ subject: hexAddress(digit), content }));
		const [describe, issue] = proofs.issueCalls(all, ' Lulus ', 99, true);
		expect(decode(ABIS.KisiProofs, describe).args).toEqual(['Lulus']);
		const topic = keccak256(stringToBytes('Lulus'));
		expect(decode(ABIS.KisiProofs, issue).args).toEqual([topic, [hexAddress('2'), hexAddress('3')], [content, content], 99]);
		expect(proofs.issueCalls([{ content }], 'Lulus', 0, false)).toHaveLength(1);
		expect(decode(ABIS.KisiProofs, proofs.revokeCall({ topic, content })).args).toEqual([topic, NOBODY, content]);
	});

	test('is not issued without a place for its secret', () => {
		synced();
		app.status!.network = 'test';
		let room = true;
		const set = spyOn(settings, 'set').mockImplementation((change) => (Object.assign(settings.stored, change), room));
		expect(keepIssued([claim], 0)).toBe(true);
		// A second try after a wrong password
		expect(keepIssued([claim], 0)).toBe(true);
		expect(issuedHere(claim.issuer)).toHaveLength(1);
		room = false;
		expect(keepIssued([document], 0)).toBe(false);
		expect(issuedHere(claim.issuer)).toHaveLength(1);
		room = true;
		forgetIssued(proofs.contentOf(claim));
		expect(issuedHere(claim.issuer)).toHaveLength(0);
		set.mockRestore();
	});

	test('keeps names out of the public part', () => {
		expect(looksLikeName('Dewi Lestari, Ijazah 2027', ['Dewi Lestari'])).toBe(true);
		expect(looksLikeName('dewi  lestari', ['Dewi Lestari'])).toBe(true);
		expect(looksLikeName('Ijazah 2027', ['Dewi Lestari', 'Ij'])).toBe(false);
		expect(looksLikeName('Kasir terbaik', ['Kas'])).toBe(false);
	});

	test('reads a class line by line', async () => {
		fakeNode({});
		synced();
		freshSettings({ contacts: [{ name: 'Dewi', address: address('2') }] });
		const { pupils, problems, total } = await readClass(`Dewi, Dewi Lestari, 91\n\nBudy, Budi\n${address('3')}\n`);
		expect(pupils.map(({ name, text }) => [name, text])).toEqual([['Dewi', 'Dewi Lestari, 91']]);
		expect(problems).toEqual([
			{ line: 3, kind: 'nobody', name: 'Budy' },
			{ line: 4, kind: 'noText', name: address('3') }
		]);
		expect(total).toBe(3);
		freshSettings();
	});

	test('is saved as a file that no spreadsheet runs', () => {
		const rows = linkRows(['a', 'b', 'c', 'd'], [{ ...claim, text: '=1+1' }], ['@x'], 'https://x.test/proof');
		expect(toCsv(rows)).toContain("'@x,Ijazah SMA 2027,'=1+1,https://x.test/proof#1");
	});
});

describe('what people type into the forms of tokens', () => {
	test('is an amount, with or without groups of thousands', () => {
		freshSettings({ decimal: '.' });
		expect(readAmount('1,000,000')).toBe('1000000');
		expect(readAmount(' 1,234.5 ')).toBe('1234.5');
		// Never a thousand times more than meant
		for (const text of ['1,5', '1,00,000', '10.000,5', 'x', '', '-1']) expect(readAmount(text)).toBeNull();
		freshSettings({ decimal: ',' });
		expect(readAmount('1.000.000')).toBe('1000000');
		expect(readAmount('1,5')).toBe('1.5');
		expect(readAmount('1.5')).toBeNull();
		expect(readCount('35')).toBe(35n);
		expect(readCount('1,5')).toBeNull();
	});

	test('is a list with one token per line', () => {
		expect(splitList('Dewi Lestari, ipfs://a/1,2.pdf\n\n  budi.kisi\thttps://x/2\nSari;\nKas')).toEqual([
			{ number: 1, typed: 'Dewi Lestari', uri: 'ipfs://a/1,2.pdf' },
			{ number: 3, typed: 'budi.kisi', uri: 'https://x/2' },
			{ number: 4, typed: 'Sari', uri: '' },
			{ number: 5, typed: 'Kas', uri: '' }
		]);
	});

	test('is a link that fits into a transaction with others', () => {
		expect(linkProblem('a'.repeat(tokens.LONGEST_LINK))).toBeNull();
		expect(linkProblem('a'.repeat(tokens.LONGEST_LINK + 1))).toBe('long');
		expect(linkProblem('é'.repeat(51))).toBe('long');
		expect(linkProblem('ipfs://a/ 3.pdf')).toBe('space');
	});

	test('is split into transactions of at most twenty', () => {
		const people = Array.from({ length: 41 }, (_, i) => i);
		const batches = batchesOf(people);
		expect(batches.map((batch) => batch.length)).toEqual([20, 20, 1]);
		expect(batches.flat()).toEqual(people);
		expect(batchesOf(people.slice(0, 20))).toHaveLength(1);
		expect(batchesOf([])).toEqual([]);
	});

	test('never makes a link of a stranger that runs in this page', () => {
		for (const uri of ['https://x/1', 'ipfs://bafy/1']) expect(linkToOpen(uri)).toBe(uri);
		for (const uri of ['http://x', 'https://kisinode.kevincode.space@x/1', 'https://:kisinode.kevincode.space@x/1', 'javascript:alert(1)', 'JavaScript:alert(1)', ' javascript:alert(1)', 'data:text/html,x', 'vbscript:x', 'x/1']) {
			expect(linkToOpen(uri)).toBeNull();
		}
	});

	test('never makes a link that opens another host than people read', () => {
		for (const uri of ['https://bank.example\t.evil.example/', 'https://bank.example\u202e/', 'https://bank.example\\@evil.example/', 'https://a.example/\u200b']) {
			expect(linkToOpen(uri)).toBeNull();
		}
		// Letters that only look like others
		expect(linkToOpen('https://b\u0430nk.example/')).toBe('https://xn--bnk-6cd.example/');
	});
});

describe('unique tokens', () => {
	const collection = hexAddress('d');
	const fake = hexAddress('e');
	const me = hexAddress('1');
	const ONE = { [collection]: ABIS.KisiCollection, [fake]: ABIS.KisiCollection, [kit.tokens]: ABIS.KisiFactory };

	/** A factory that has made `collection`, whose tokens belong to `owners`. */
	function node(owners: Record<string, string>, quoted = true, real: string[] = [collection]) {
		fakeNode({
			account: () => ({ codeBytes: 10 }),
			quote: () => ({ answer: { success: quoted } }),
			read: (to: string, data: Hex) => {
				const abi = ONE[to.replace('kisi', '0x')];
				const { functionName, args } = decodeFunctionData({ abi, data });
				const owner = owners[String(args?.[0])];
				const answers: Record<string, unknown> = {
					creatorOf: real.includes(String(args?.[0]).toLowerCase()) ? hexAddress('2') : NOBODY,
					name: 'Tickets',
					ownerOf: owner,
					tokenURI: `ipfs://x/${args?.[0]}`
				};
				if (functionName === 'ownerOf' && !owner) return { success: false, output: '' };
				const output = encodeFunctionResult({ abi, functionName, result: answers[functionName] } as never).slice(2);
				return { success: true, output };
			}
		});
	}

	/** What a server claims was sent to this wallet. */
	const claims = (...all: [string, bigint][]) =>
		spyOn(rpc, 'ask').mockImplementation((async (method: string) => {
			if (method === 'eth_blockNumber') return '0x5';
			const topics = (id: bigint) =>
				encodeEventTopics({ abi: ABIS.KisiCollection, eventName: 'Transfer', args: { from: NOBODY, to: me, tokenId: id } } as never);
			// The second one is like the payment of a token, and has no number
			return [
				...all.map(([address, id]) => ({ address, topics: topics(id), data: '0x', blockNumber: '0x1' })),
				{ address: collection, topics: topics(1n).slice(0, 3), data: '0x', blockNumber: '0x1' }
			];
		}) as never);

	test('are those that this wallet still owns, of the factory only, the newest first', async () => {
		node({ '1': me, '2': hexAddress('3'), '3': me });
		claims([collection, 1n], [collection, 2n], [fake, 1n], [collection, 3n], [collection, 1n], [collection, 9n]);
		const { tokens: owned, more } = await ownedTokens();
		expect(owned.map(({ id }) => id)).toEqual([1n, 3n]);
		expect(owned[0]).toMatchObject({ collection: address('d'), name: 'Tickets', creator: address('2') });
		expect(more).toBe(false);
	});

	test('are not all listed if somebody has sent very many', async () => {
		const ids = Array.from({ length: MOST_SHOWN + 1 }, (_, i) => BigInt(i + 1));
		node(Object.fromEntries(ids.map((id) => [String(id), me])));
		claims(...ids.map((id): [string, bigint] => [collection, id]));
		const { tokens: owned, more } = await ownedTokens();
		expect(owned).toHaveLength(MOST_SHOWN);
		expect(owned[0].id).toBe(BigInt(MOST_SHOWN + 1));
		expect(more).toBe(true);
	});

	test('of contacts are not pushed out by those of strangers', async () => {
		freshSettings({ contacts: [{ name: 'Sekolah', address: address('2') }] });
		const ids = Array.from({ length: MOST_SHOWN + 5 }, (_, i) => BigInt(i + 1));
		const other = `0x${'c'.repeat(40)}`;
		Object.assign(ONE, { [other]: ABIS.KisiCollection });
		node(Object.fromEntries(ids.map((id) => [String(id), me])), true, [collection, other]);
		const sent = claims([collection, 1n], ...ids.map((id): [string, bigint] => [other, id]));
		const usual = sent.getMockImplementation()!;
		const created = encodeEventTopics({ abi: ABIS.KisiFactory, eventName: 'CollectionCreated', args: { creator: hexAddress('2') } } as never);
		const event = ABIS.KisiFactory.find((item: any) => item.name === 'CollectionCreated') as any;
		const names = event.inputs.filter(({ indexed }: any) => !indexed);
		const values = names.map(({ type }: any) => (type === 'address' ? collection : type === 'string' ? 'x' : 1n));
		const indexed = event.inputs.filter(({ indexed }: any) => indexed).map(({ name }: any) => name);
		expect(indexed).toContain('creator');
		const args = Object.fromEntries(indexed.map((name: string) => [name, name === 'creator' ? hexAddress('2') : collection]));
		const topics = encodeEventTopics({ abi: ABIS.KisiFactory, eventName: 'CollectionCreated', args } as never);
		sent.mockImplementation((async (method: string, filter: any) =>
			filter?.topics?.[0] === created[0]
				? [{ address: filter.address, topics, data: encodeAbiParameters(names, values), blockNumber: '0x1' }]
				: (usual as any)(method, filter)) as never);
		const { tokens: owned, more } = await ownedTokens();
		expect(owned[0]).toMatchObject({ collection: address('d'), id: 1n });
		expect([owned.length, more]).toEqual([MOST_SHOWN, true]);
		expect((await ownedTokens(2 * MOST_SHOWN)).tokens).toHaveLength(MOST_SHOWN + 6);
	});

	test('of a collection are read from the newest one down, without destroyed ones', async () => {
		node({ '5': me, '3': hexAddress('3') });
		expect(await tokensIn(address('d'), 5n, 2)).toEqual([{ id: 5n, owner: address('1'), uri: 'ipfs://x/5' }]);
		expect((await tokensIn(address('d'), 5n, 10)).map(({ id }) => id)).toEqual([5n, 3n]);
		expect(await tokensIn(address('d'), 0n, 4)).toEqual([]);
	});

	test('do not get lost in a contract that cannot hold them', async () => {
		node({}, false);
		expect(await canHold(address('d'), { address: address('4'), hex: hexAddress('4') })).toBe(false);
		node({}, true);
		expect(await canHold(address('d'), { address: address('4'), hex: hexAddress('4') })).toBe(true);
	});
});

describe('a token of the factory', () => {
	const token = hexAddress('d');
	const me = hexAddress('1');

	function node(creator: string, owner: string) {
		fakeNode({
			read: (to: string, data: Hex) => {
				const abi = to.replace('kisi', '0x') === kit.tokens ? ABIS.KisiFactory : ABIS.KisiToken;
				const { functionName } = decodeFunctionData({ abi, data });
				const result = { creatorOf: creator, owner, totalSupply: 10n, cap: 100n }[functionName as 'cap'];
				return { success: true, output: encodeFunctionResult({ abi, functionName, result } as never).slice(2) };
			}
		});
	}

	test('tells its maker and who may make more what they can do, and nobody else', async () => {
		node(me, NOBODY);
		expect(await tokens.madeToken(token)).toEqual({ owner: null, mine: true, supply: 10n, cap: 100n });
		node(hexAddress('2'), me);
		expect(await tokens.madeToken(token)).toMatchObject({ owner: address('1'), mine: false });
		node(hexAddress('2'), hexAddress('3'));
		expect(await tokens.madeToken(token)).toBeNull();
		node(NOBODY, me);
		expect(await tokens.madeToken(token)).toBeNull();
	});
});
