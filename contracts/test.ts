/**
 * Uses a node the way applications for Ethereum do, with their two most common
 * libraries. Needs the path of the program: bun test.ts ../target/release/kisinode
 */
import { spawn, spawnSync } from 'node:child_process';
import { deepStrictEqual as same, ok, rejects } from 'node:assert';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { Contract, Interface, JsonRpcProvider, WebSocketProvider } from 'ethers';
import {
	createPublicClient,
	defineChain,
	encodeFunctionData,
	erc20Abi,
	getAddress,
	http,
	parseEventLogs,
	webSocket
} from 'viem';
import type { Abi, Address, Hash } from 'viem';
import draw from './build/Lottery.json';
import probe from './build/Probe.json';

const program = resolve(process.argv[2] ?? '../target/release/kisinode');
const dir = mkdtempSync(join(tmpdir(), 'kisinode-'));
const env = { ...process.env, KISINODE_PASSWORD: 'kata sandi uji' };

function run(...args: string[]) {
	const { status, stdout, stderr } = spawnSync(program, args, { cwd: dir, env, encoding: 'utf8' });
	ok(status === 0, `${args.join(' ')}: ${stderr}`);
	return stdout;
}
const after = (text: string, label: string) => {
	const line = text.split('\n').findIndex((line) => line.startsWith(label));
	ok(line >= 0, `no ${label} in ${text}`);
	// The address in the format of Ethereum follows on the next line
	return text.split('\n')[line + 1].trim() as Address;
};

run('wallet', 'create', 'a.kisi');
run('init', 'net', '--wallet', 'a.kisi', '--slot-seconds', '1');
// The rules of the public network after its next upgrade
const { rules } = JSON.parse(readFileSync(join(dir, 'net/genesis.json'), 'utf8'));
const upgrade = { slot: 1, contracts: true, extended: true, rules: { ...rules, gas_limit: 60_000_000 } };
writeFileSync(join(dir, 'net/upgrades.json'), JSON.stringify([upgrade]));
const node = spawn(
	program,
	['run', 'net', '--wallet', 'a.kisi', '--listen', '127.0.0.1:0', '--rpc', '127.0.0.1:0'],
	{ cwd: dir, env, stdio: ['ignore', 'pipe', 'inherit'] }
);
const urls = await new Promise<Record<string, string>>((resolve) => {
	const found: Record<string, string> = {};
	node.stdout.on('data', (data: Buffer) => {
		for (const [, name, url] of data.toString().matchAll(/^(API|RPC): (\S+)$/gm)) found[name] = url;
		if (found.API && found.RPC) resolve(found);
	});
});

try {
	const api = ['--node', urls.API];
	const token = after(
		run('contract', 'deploy', 'a.kisi', join(import.meta.dir, 'build/Token.json'), 'Kopi', 'KOPI', '5000', ...api),
		'Contract:'
	);
	const probeAddress = after(
		run('contract', 'deploy', 'a.kisi', join(import.meta.dir, 'build/Probe.json'), ...api),
		'Contract:'
	);
	const alice = after(run('wallet', 'show', 'a.kisi', ...api), 'Address:');
	const bob = getAddress(`0x${'b0'.repeat(20)}`);
	const paid = run('contract', 'call', 'a.kisi', token, 'transfer(address,uint256)', bob, '70', ...api);
	const hash = `0x${paid.match(/Transaction ([0-9a-f]{64})/)![1]}` as Hash;

	// --- viem
	const chain = defineChain({
		id: 5474,
		name: 'Kisinode',
		nativeCurrency: { name: 'Kisi', symbol: 'KISI', decimals: 18 },
		rpcUrls: { default: { http: [urls.RPC] } },
		contracts: { multicall3: { address: '0xcA11bde05977b3631167028862bE2a173976CA11' } }
	});
	const viem = createPublicClient({ chain, transport: http(undefined, { batch: true }) });
	const erc20 = { address: token, abi: erc20Abi } as const;
	const read = (functionName: 'name' | 'symbol') => viem.readContract({ ...erc20, functionName });
	same(await viem.getChainId(), 5474);
	same(await Promise.all([read('name'), read('symbol')]), ['Kopi', 'KOPI']);
	const balanceOf = (owner: Address, blockNumber?: bigint) =>
		viem.readContract({ ...erc20, functionName: 'balanceOf', args: [owner], blockNumber });
	same(await Promise.all([balanceOf(alice), balanceOf(bob)]), [4930n, 70n]);

	const receipt = await viem.waitForTransactionReceipt({ hash });
	same([receipt.status, receipt.blockNumber], ['success', 3n]);
	const [transfer] = parseEventLogs({ abi: erc20Abi, logs: receipt.logs });
	ok(transfer.eventName === 'Transfer');
	same(transfer.args, { from: alice, to: bob, value: 70n });
	same(await balanceOf(bob, 2n), 0n);

	const block = await viem.getBlock({ includeTransactions: true, blockNumber: 3n });
	same(block.transactions[0].hash, hash);
	same(block.transactions[0].from.toLowerCase(), alice.toLowerCase());
	same((await viem.getBlock({ blockHash: block.hash })).number, 3n);
	same((await viem.getTransaction({ hash })).nonce, 2);
	const created = await viem.getTransactionReceipt({
		hash: (await viem.getBlock({ blockNumber: 1n })).transactions[0]
	});
	same(created.contractAddress!.toLowerCase(), token.toLowerCase());
	ok((await viem.getCode({ address: token }))!.length > 1000);
	ok((await viem.getBalance({ address: alice })) > 999_999n * 10n ** 18n);
	const fees = await viem.estimateFeesPerGas();
	ok(fees.maxFeePerGas > 0n);
	const history = await viem.getFeeHistory({ blockCount: 3, rewardPercentiles: [10, 50] });
	same([history.baseFeePerGas.length, history.reward!.length], [4, 3]);

	const events = await viem.getContractEvents({ ...erc20, eventName: 'Transfer', args: { to: bob }, fromBlock: 0n });
	same(events.map(({ args, blockNumber }) => [args.value, blockNumber]), [[70n, 3n]]);
	same(await viem.getContractEvents({ ...erc20, eventName: 'Approval', fromBlock: 0n }), []);

	// Errors keep their meaning
	const probeCall = { address: probeAddress, abi: probe.abi as Abi, account: alice };
	await rejects(viem.simulateContract({ ...probeCall, functionName: 'fail', args: [3n] }), /TooLow\(uint256 wanted, uint256 given\)[^]*\(5, 3\)/);
	await rejects(viem.simulateContract({ ...probeCall, functionName: 'deposit', value: 5n }), /send exactly 1 KISI/);
	const gas = await viem.estimateContractGas({ ...probeCall, functionName: 'store', args: [1n, 2n] });
	ok(gas > 21_000n && gas < 2_000_000n);
	ok((await viem.getBlock()).gasLimit === 60_000_000n);
	await rejects(viem.sendRawTransaction({ serializedTransaction: '0x02f8' }), /quantum/);

	// --- Contracts that every network has
	const both = await viem.multicall({
		contracts: [
			{ ...erc20, functionName: 'symbol' },
			{ ...erc20, functionName: 'balanceOf', args: [bob] }
		]
	});
	same(both.map(({ result }) => result), ['KOPI', 70n]);
	const factory = '0x4e59b44847b379578588920cA78FbF26c0B4956C';
	ok((await viem.getCode({ address: factory }))!.length > 100);
	const wrapped = { address: '0x4b49534900000000000000000000000000000001', abi: erc20Abi } as const;
	same(await viem.readContract({ ...wrapped, functionName: 'symbol' }), 'WKISI');

	// --- A lottery with random numbers. The same person takes all seats
	const lottery = after(
		run('contract', 'deploy', 'a.kisi', join(import.meta.dir, 'build/Lottery.json'), ...api),
		'Contract:'
	);
	const game = { address: lottery, abi: draw.abi as Abi } as const;
	const play = (what: string, ...more: string[]) => run('contract', 'call', 'a.kisi', lottery, what, ...more, ...api);
	for (let seat = 0; seat < 3; seat++) play('join()', '--value', '0.1');
	const decidedBy = (await viem.readContract({ ...game, functionName: 'decidedBy' })) as bigint;
	same(decidedBy, (await viem.getBlockNumber({ cacheTime: 0 })) + 1n);
	// This transaction is in the deciding block, and must not see its number
	play('finish()');
	same(await viem.readContract({ ...game, functionName: 'round' }), 0n);
	play('finish()');
	same(await viem.readContract({ ...game, functionName: 'round' }), 1n);
	const [won] = await viem.getContractEvents({ ...game, eventName: 'Won', fromBlock: 0n });
	same((won as any).args.prize, 3n * 10n ** 17n);
	play('claim()');
	same(await viem.getBalance({ address: lottery }), 0n);

	// --- Trying things out
	const rich = `0x${'ab'.repeat(20)}` as const;
	const transferCall = { ...erc20, functionName: 'transfer', args: [bob, 1n] } as const;
	await rejects(viem.simulateContract({ ...transferCall, account: rich }), /reverted/);
	// Returns the number 7, whoever asks
	const seven = '0x60075f5260205ff3';
	const stateOverride = [{ address: rich, code: seven, balance: 2n ** 255n }] as const;
	const { data } = await viem.call({ to: rich, stateOverride: [...stateOverride] });
	same(BigInt(data!), 7n);
	same((await viem.call({ to: rich })).data, undefined);
	const { results } = await viem.simulateCalls({
		account: alice,
		calls: [
			{ to: token, ...transferCall },
			{ to: token, abi: erc20Abi, functionName: 'balanceOf', args: [bob] },
			{ to: bob, value: 5n }
		]
	});
	same(results.map(({ status, result }) => [status, result]), [['success', true], ['success', 71n], ['success', null]]);
	const [moved] = await viem.simulateBlocks({
		traceTransfers: true,
		blocks: [{ calls: [{ account: alice, to: bob, value: 5n }], stateOverrides: [{ address: alice, balance: 9n }] }]
	});
	same(BigInt(moved.calls[0].logs![0].data), 5n);
	const { accessList, gasUsed } = await viem.createAccessList({ account: alice, to: token, data: encodeFunctionData(transferCall) });
	same(accessList, []);
	ok(gasUsed > 0n);

	// --- What happened inside of a transaction
	const ask = (method: string, ...params: unknown[]) => viem.request({ method, params } as any) as Promise<any>;
	const callTracer = { tracer: 'callTracer', tracerConfig: { withLog: true } };
	const trace = await ask('debug_traceTransaction', hash, callTracer);
	same([trace.type, trace.from, trace.to, trace.logs.length], ['CALL', alice.toLowerCase(), token.toLowerCase(), 1]);
	same(BigInt(trace.gasUsed), receipt.gasUsed);
	same((await ask('debug_traceBlockByNumber', '0x3', callTracer))[0], { txHash: hash, result: trace });
	const failed = await ask(
		'debug_traceCall',
		{ from: alice, to: probeAddress, data: encodeFunctionData({ abi: probe.abi as Abi, functionName: 'deposit' }) },
		'latest',
		callTracer
	);
	same([failed.error, failed.revertReason], ['execution reverted', 'send exactly 1 KISI']);
	await rejects(ask('debug_traceTransaction', hash), /callTracer/);

	// --- Small things that tools ask for
	same(await ask('web3_sha3', '0x'), '0xc5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470');
	same((await ask('eth_getTransactionBySenderAndNonce', alice, '0x2')).hash, hash);
	same(await ask('eth_getTransactionBySenderAndNonce', alice, '0x99'), null);
	same(await ask('txpool_status'), { pending: '0x0', queued: '0x0' });
	const { extended, rules: now } = await ask('kisi_getRules');
	same([extended, now.gasLimit], [true, '0x3938700']);
	same((await ask('kisi_getRandomness', 'latest')).isRandom, true);
	same(await ask('kisi_getSessions', alice), []);

	// --- ethers
	const ethers = new JsonRpcProvider(urls.RPC);
	same((await ethers.getNetwork()).chainId, 5474n);
	const contract = new Contract(token, erc20Abi, ethers);
	same(await contract.symbol(), 'KOPI');
	same(await contract.balanceOf(bob), 70n);
	const full = (await ethers.getBlock(3, true))!;
	same(full.prefetchedTransactions[0].hash, hash);
	same((await ethers.getTransaction(hash))!.to!.toLowerCase(), token.toLowerCase());
	const found = (await ethers.getTransactionReceipt(hash))!;
	same([found.status, found.logs.length, found.hash], [1, 1, hash]);
	const past = await contract.queryFilter(contract.filters.Transfer(null, bob), 0);
	same(past.length, 1);
	const failing = new Contract(probeAddress, new Interface(probe.abi), ethers);
	await rejects(failing.fail.staticCall(3), (error: any) => error.revert?.name === 'TooLow' && error.revert.args[1] === 3n);
	ok((await ethers.getFeeData()).maxFeePerGas! > 0n);

	// Both notice an event when it happens
	const seen = Promise.all([
		new Promise((resolve) => {
			const unwatch = viem.watchContractEvent({
				...erc20,
				eventName: 'Transfer',
				pollingInterval: 200,
				onLogs: ([{ args }]) => (unwatch(), resolve(args.value))
			});
		}),
		new Promise((resolve) => contract.once('Transfer', (_from, _to, value) => resolve(value)))
	]);
	// The same over a WebSocket, which tells by itself
	const address = urls.RPC.replace('http', 'ws');
	const live = createPublicClient({ chain, transport: webSocket(address) });
	same(await live.getBlockNumber(), await viem.getBlockNumber({ cacheTime: 0 }));
	const socket = new WebSocketProvider(address);
	const told = Promise.all([
		new Promise((resolve) => live.watchBlockNumber({ onBlockNumber: resolve })),
		new Promise((resolve) => live.watchContractEvent({ ...erc20, eventName: 'Transfer', onLogs: ([{ args }]) => resolve(args.value) })),
		new Promise((resolve) => live.watchPendingTransactions({ onTransactions: ([hash]) => resolve(hash.length) })),
		new Promise((resolve) => socket.once('block', resolve))
	]);
	await Bun.sleep(1500);
	run('contract', 'call', 'a.kisi', token, 'transfer(address,uint256)', bob, '5', ...api);
	const late = Bun.sleep(20_000).then(() => 'too late');
	same(await Promise.race([seen, late]), [5n, 5n]);
	const height = await viem.getBlockNumber({ cacheTime: 0 });
	same(await Promise.race([told, late]), [height, 5n, 66, Number(height)]);
	await socket.destroy();
	await contract.removeAllListeners();
	ethers.destroy();

	// Websites can use it as well
	const preflight = await fetch(urls.RPC, { method: 'OPTIONS' });
	same([preflight.status, preflight.headers.get('access-control-allow-origin')], [204, '*']);
	const local = await fetch(`${urls.API}/rpc`, { method: 'OPTIONS' });
	same(local.headers.get('access-control-allow-origin'), null);
	console.log('viem and ethers can use the node');
} finally {
	node.kill('SIGKILL');
	rmSync(dir, { recursive: true });
}
process.exit(0);
