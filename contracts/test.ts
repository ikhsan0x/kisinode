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
import solc from 'solc';
import {
	concatHex,
	createPublicClient,
	defineChain,
	domainSeparator,
	encodeDeployData,
	encodeFunctionData,
	erc20Abi,
	formatEther,
	getAddress,
	http,
	parseEther,
	parseEventLogs,
	size,
	toFunctionSignature,
	toHex,
	webSocket,
	zeroAddress
} from 'viem';
import type { Abi, AbiFunction, Address, Hash, Hex } from 'viem';
import * as sdk from '../sdk/src/contracts';
import draw from './build/Lottery.json';
import probe from './build/Probe.json';
import subscription from './build/Subscription.json';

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
const upgrade = { slot: 1, contracts: true, extended: true, services: true, revised: true, rules: { ...rules, gas_limit: 60_000_000 } };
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
	await guide(viem, api, alice, token);
	console.log('the examples of docs/DAPPS.md work');
	await kit(viem, api, alice);
	console.log('tools understand tokens, shared wallets and proofs');
} finally {
	node.kill('SIGKILL');
	rmSync(dir, { recursive: true });
}
process.exit(0);

/** The contracts of `src/kit` with the tools of others. What they do is in core/tests/kit.rs. */
async function kit(viem: ReturnType<typeof createPublicClient>, api: string[], alice: Address) {
	const build = (name: string) => join(import.meta.dir, `build/${name}.json`);
	const abiOf = (name: string) => JSON.parse(readFileSync(build(name), 'utf8')).abi as Abi;
	const deploy = (name: string, ...args: string[]) =>
		after(run('contract', 'deploy', 'a.kisi', build(name), ...args, ...api), 'Contract:');
	const tokens = {
		address: deploy('KisiFactory', deploy('KisiToken'), deploy('KisiCollection')),
		abi: abiOf('KisiFactory')
	};
	const salt = toHex(1, { size: 32 });
	const other = getAddress(`0x${'b1'.repeat(20)}`);
	const config = { name: 'Kopi', symbol: 'KOPI', decimals: 2, supply: 5n, cap: 9n, owner: alice };
	const create = { ...tokens, account: alice, functionName: 'createToken' };
	const { result } = await viem.simulateContract({ ...create, args: [config, salt] });
	same(result, await viem.readContract({ ...tokens, functionName: 'tokenAddress', args: [alice, salt] }));

	const wallets = { address: deploy('SharedWalletFactory', deploy('SharedWallet')), abi: abiOf('SharedWalletFactory') };
	const args = [[alice, other], 2, salt];
	const wallet = (await viem.readContract({ ...wallets, functionName: 'walletAddress', args })) as Address;
	run('contract', 'call', 'a.kisi', wallets.address, 'createWallet(address[],uint8,bytes32)', `[${alice},${other}]`, '2', salt, ...api);
	same(await viem.readContract({ ...wallets, functionName: 'isWallet', args: [wallet] }), true);
	const shared = { address: wallet, abi: abiOf('SharedWallet') };
	same(await viem.readContract({ ...shared, functionName: 'owners' }), args[0]);
	// What a wallet shows before somebody signs
	const { domain } = await viem.getEip712Domain({ address: wallet });
	const expected = { name: 'Kisi Shared Wallet', version: '1', chainId: 5474, verifyingContract: wallet };
	same({ ...expected, ...domain }, { ...domain, ...expected });
	same(await viem.readContract({ ...shared, functionName: 'DOMAIN_SEPARATOR' }), domainSeparator({ domain: expected }));
	await rejects(viem.simulateContract({ ...shared, account: getAddress(`0x${'b2'.repeat(20)}`), functionName: 'approve', args: [1n] }), /NotAnOwner/);

	const proofs = { address: deploy('KisiProofs'), abi: abiOf('KisiProofs') };
	const proof = [salt, alice, salt];
	run('contract', 'call', 'a.kisi', proofs.address, 'issue(bytes32,address,bytes32,uint40,string)', ...proof, '0', 'Lulus', ...api);
	same(await viem.readContract({ ...proofs, functionName: 'isValid', args: [alice, ...proof] }), true);
	const [issued] = await viem.getContractEvents({ ...proofs, eventName: 'Issued', fromBlock: 0n });
	same((issued as any).args.note, 'Lulus');
}

/** The Solidity examples of the guide, compiled exactly as they are written there. */
function examples() {
	const text = readFileSync(join(import.meta.dir, '../docs/DAPPS.md'), 'utf8');
	const blocks = [...text.matchAll(/```solidity\n(.*?)```/gs)].map(([, code]) => code);
	const sources = blocks.filter((code) => code.includes('\ncontract '));
	const input = {
		language: 'Solidity',
		sources: Object.fromEntries(sources.map((content, i) => [`guide${i}.sol`, { content }])),
		settings: { evmVersion: 'osaka', outputSelection: { '*': { '*': ['abi', 'evm.bytecode.object'] } } }
	};
	const imported = (path: string) => ({ contents: readFileSync(join(import.meta.dir, 'src', path), 'utf8') });
	const { contracts, errors = [] } = JSON.parse(solc.compile(JSON.stringify(input), { import: imported }));
	same(errors, []);
	const all = Object.values(contracts).flatMap((file: any) => Object.entries(file));
	return Object.fromEntries(
		all.map(([name, { abi, evm }]: any) => [name, { abi: abi as Abi, bytecode: `0x${evm.bytecode.object}` as Hex }])
	);
}

/** What the guide shows, in the order of its sections. The wallet of a website would sign
 * instead of the command line, with the same calls. */
async function guide(viem: ReturnType<typeof createPublicClient>, api: string[], alice: Address, token: Address) {
	const { addresses, multiSendAbi, vrfAbi, schedulerAbi, namesAbi, createxAbi } = sdk;
	const code = examples();
	const deploy = (name: string, compiled: object) => {
		writeFileSync(join(dir, `${name}.json`), JSON.stringify(compiled));
		return after(run('contract', 'deploy', 'a.kisi', `${name}.json`, ...api), 'Contract:');
	};
	const text = (value: unknown): string => (Array.isArray(value) ? `[${value.map(text)}]` : String(value));
	const send = (to: Address, abi: Abi | readonly unknown[], name: string, args: unknown[], value = 0n) => {
		const item = (abi as Abi).find((item) => item.type === 'function' && item.name === name) as AbiFunction;
		const sent = run('contract', 'call', 'a.kisi', to, toFunctionSignature(item), ...args.map(text), '--value', formatEther(value), ...api);
		return `0x${sent.match(/Transaction ([0-9a-f]{64})/)![1]}` as Hash;
	};
	/** Waits for what no transaction of anybody brings. */
	const event = async (address: Address, abi: Abi | readonly unknown[], eventName: string) => {
		for (let tries = 0; tries < 100; tries++) {
			const logs = await viem.getContractEvents({ address, abi: abi as Abi, eventName, fromBlock: 0n });
			if (logs.length > 0) return logs as any[];
			await Bun.sleep(200);
		}
		throw new Error(`${eventName} has not happened`);
	};
	const balance = (owner: Address) =>
		viem.readContract({ address: token, abi: erc20Abi, functionName: 'balanceOf', args: [owner] });
	const someone = (byte: string) => getAddress(`0x${byte.repeat(20)}`);

	// --- The ABIs of the library are those of the compiled contracts
	const plain = (abi: readonly any[]) =>
		abi.filter((item) => item.name !== 'run').map((item) =>
			JSON.stringify(item, (key, value) => (key === 'internalType' || value === false ? undefined : value && value.constructor === Object ? Object.fromEntries(Object.entries(value).sort()) : value))
		).sort();
	for (const [name, abi] of Object.entries({
		MultiSend: multiSendAbi, KisiVrf: vrfAbi, KisiScheduler: schedulerAbi, KisiNames: namesAbi, WrappedKisi: sdk.wrappedKisiAbi
	})) {
		const built = JSON.parse(readFileSync(join(import.meta.dir, `build/${name}.json`), 'utf8'));
		same(plain(abi), plain(built.abi), name);
	}
	for (const [name, address] of Object.entries(addresses)) ok(await viem.getCode({ address }), name);

	// --- Random numbers on request
	const dice = deploy('dice', code.Dice);
	const rolling = { address: dice, abi: code.Dice.abi };
	const data = encodeFunctionData({ ...rolling, functionName: 'rawFulfillRandomWords', args: [0n, [5n]] });
	const stateOverride = [{ address: addresses.vrf, code: '0x' }] as const;
	const gas = (to: Address) =>
		viem.estimateGas({ account: addresses.vrf, to, data, stateOverride: [...stateOverride] });
	const needed = (await gas(dice)) - (await gas(someone('de')));
	ok(needed > 230_000n && needed < 350_000n, `the callback needs ${needed}`);
	console.log('the callback of Dice needs', needed, 'gas');
	const price = await viem.readContract({ address: addresses.vrf, abi: vrfAbi, functionName: 'requestPrice', args: [1, 350_000] });
	ok(price > 0n);
	send(dice, code.Dice.abi, 'roll', [], price + price / 4n);
	const [fulfilled] = await event(addresses.vrf, vrfAbi, 'Fulfilled');
	ok(fulfilled.args.success);
	const face = (await viem.readContract({ ...rolling, functionName: 'faces', args: [alice] })) as bigint;
	ok(face >= 1n && face <= 6n);
	same(await viem.getBalance({ address: dice }), 0n);
	await rejects(viem.simulateContract({ ...rolling, account: alice, functionName: 'roll', value: price - 1n }), /send more/);

	// --- Scheduled calls: a subscription with a token and one with KISI
	const plan = deploy('subscription', subscription);
	const planAbi = subscription.abi as Abi;
	const shop = someone('5a');
	const amount = parseEther('5');
	const gasLimit = 500_000;
	const month = 30 * 24 * 3600;
	// The test token has only 5,000 of its smallest unit
	const tokens = 5n;
	const schedule = async (token: Address, amount: bigint, perCall: bigint) => {
		const data = encodeFunctionData({ abi: planAbi, functionName: 'pay', args: [shop, token, amount] });
		const { baseFeePerGas } = await viem.getBlock();
		const fee = 2n * ((BigInt(gasLimit) * 64n) / 63n + 2_000_000n + 400n * BigInt(size(data))) * baseFeePerGas!;
		const start = BigInt(Math.floor(Date.now() / 1000) + 3);
		const args = [plan, data, perCall, gasLimit, start, month, 12];
		send(addresses.scheduler, schedulerAbi, 'schedule', args, 12n * (perCall + fee));
	};
	send(token, erc20Abi, 'approve', [plan, 12n * tokens]);
	await schedule(token, tokens, 0n);
	await schedule(zeroAddress, amount, amount);
	const jobs = () =>
		viem.readContract({ address: addresses.scheduler, abi: schedulerAbi, functionName: 'jobsOf', args: [alice, 0n, 100n] });
	const ids = await jobs();
	same(ids.length, 2);
	const nonce = await viem.getTransactionCount({ address: alice });
	let paid: any[] = [];
	for (let tries = 0; paid.length < 2 && tries < 100; tries++) {
		await Bun.sleep(200);
		paid = await event(plan, planAbi, 'Paid');
	}
	same(paid.map(({ args }) => [args.payer, args.receiver, args.amount]), [[alice, shop, tokens], [alice, shop, amount]]);
	// Nobody has sent anything for this
	same(await viem.getTransactionCount({ address: alice }), nonce);
	same(await balance(shop), tokens);
	same(await viem.getBalance({ address: shop }), amount);
	for (const id of ids) send(addresses.scheduler, schedulerAbi, 'cancel', [id]);
	same(await jobs(), []);
	send(addresses.scheduler, schedulerAbi, 'claim', [alice]);
	same(await viem.getBalance({ address: addresses.scheduler }), 0n);
	// Only the scheduler, with exactly the KISI of the amount
	const pay = { address: plan, abi: planAbi, functionName: 'pay' } as const;
	await rejects(viem.simulateContract({ ...pay, account: alice, args: [shop, token, 1n] }), /OnlyScheduler/);
	const override = [{ address: addresses.scheduler, code: '0x', balance: 10n ** 18n }] as const;
	const scheduler = { account: addresses.scheduler, stateOverride: [...override] };
	await rejects(viem.simulateContract({ ...pay, ...scheduler, args: [shop, token, 1n], value: 1n }), /WrongValue/);
	await rejects(viem.simulateContract({ ...pay, ...scheduler, args: [shop, zeroAddress, 2n], value: 1n }), /WrongValue/);

	// --- Payments to many
	const [ani, budi] = [someone('a1'), someone('b1')];
	send(addresses.multiSend, multiSendAbi, 'disperseEther', [[ani, budi], [parseEther('1'), parseEther('2')]], parseEther('3'));
	same(await viem.getBalance({ address: budi }), parseEther('2'));
	send(token, erc20Abi, 'approve', [addresses.multiSend, 30n]);
	send(addresses.multiSend, multiSendAbi, 'disperseToken', [token, [ani, budi], [10n, 20n]]);
	same([await balance(ani), await balance(budi)], [10n, 20n]);
	const payroll = deploy('payroll', code.Payroll);
	send(payroll, code.Payroll.abi, 'pay', [[ani], [5n]], 5n);
	same(await viem.getBalance({ address: ani }), parseEther('1') + 5n);
	const tooMuch = { address: payroll, abi: code.Payroll.abi, account: alice, functionName: 'pay' };
	await rejects(viem.simulateContract({ ...tooMuch, args: [[ani], [5n]], value: 6n }), /reverted/);

	// --- Names
	const rpc = viem.transport.url!;
	const names = { address: addresses.names, abi: namesAbi } as const;
	// The library and the contract agree on what a name is
	const word = (label: string) => toHex(label, { size: 32 });
	for (const label of ['abc', 'budi-2', 'a'.repeat(32), 'ab', '-ab', 'ab-', 'a--b', 'a.b', 'a_b', 'bu di', 'bud\u00ef']) {
		const accepted = await viem.readContract({ ...names, functionName: 'price', args: [word(label), 1] }).then(() => true, () => false);
		same(sdk.nameWord(label) !== undefined, accepted, label);
		same(sdk.readName(word(label)), accepted ? `${label}.kisi` : undefined, label);
	}
	same(sdk.nameWord('Budi.KISI'), word('budi'));
	// The sign for Kelvin becomes a k with `toLowerCase`
	same(sdk.nameWord('\u212Aiki'), undefined);
	same(sdk.nameWord('a'.repeat(33)), undefined);
	same(sdk.readName(`0x616263006400${'0'.repeat(52)}`), undefined);
	same(await sdk.resolveName('budi.kisi', rpc), undefined);
	same(await sdk.nameOf(alice, rpc), undefined);

	const budiWord = sdk.nameWord('budi')!;
	const secret = toHex(crypto.getRandomValues(new Uint8Array(32)));
	const commitment = await viem.readContract({ ...names, functionName: 'commitmentOf', args: [budiWord, alice, secret] });
	send(names.address, namesAbi, 'commit', [commitment]);
	const value = await viem.readContract({ ...names, functionName: 'price', args: [budiWord, 1] });
	// The second step only works after a minute (kips/kip-20.md)
	const register = { ...names, account: alice, functionName: 'register', args: [budiWord, alice, 1, secret], value } as const;
	await rejects(viem.simulateContract(register), /CommitmentTooNew/);
	while (await viem.simulateContract(register).then(() => false, () => true)) await Bun.sleep(1_000);
	send(names.address, namesAbi, 'register', [budiWord, alice, 1, secret], value);
	send(names.address, namesAbi, 'setPrimary', [budiWord]);
	const found = (await sdk.resolveName('Budi.kisi', rpc))!;
	same([found.name, getAddress(found.address)], ['budi.kisi', alice]);
	same(await sdk.nameOf(alice, rpc), { name: 'budi.kisi', address: alice });
	const tip = deploy('tip', code.Tip);
	send(tip, code.Tip.abi, 'tip', [budiWord, alice], 1n);
	const moved = { address: tip, abi: code.Tip.abi, account: alice, functionName: 'tip', value: 1n };
	await rejects(viem.simulateContract({ ...moved, args: [budiWord, budi] }), /moved/);
	await rejects(viem.simulateContract({ ...moved, args: [word('nobody'), zeroAddress] }), /moved/);

	// --- CREATE3
	const salt = concatHex([alice, '0x00', toHex('my box', { size: 11 })]);
	const create = {
		address: addresses.createx,
		abi: createxAbi,
		functionName: 'deployCreate3',
		args: [salt, encodeDeployData({ ...code.Box, args: [7n] })]
	} as const;
	const { result: box } = await viem.simulateContract({ account: alice, ...create });
	same(await viem.getCode({ address: box }), undefined);
	send(create.address, createxAbi, 'deployCreate3', [...create.args]);
	same(await viem.readContract({ address: box, abi: code.Box.abi, functionName: 'size' }), 7n);
	// Another code would go to the same place, and others get another one with the same salt
	const other = encodeDeployData({ ...code.Box, args: [8n] });
	const at = (account: Address) =>
		viem.simulateContract({ account, ...create, args: [salt, other] });
	await rejects(at(alice), /FailedContractCreation/);
	ok((await at(budi)).result !== box);
}
