/**
 * Uses a node the way applications for Ethereum do, with their two most common
 * libraries. Needs the path of the program: bun test.ts ../target/release/kisinode
 */
import { spawn, spawnSync } from 'node:child_process';
import { deepStrictEqual as same, ok, rejects } from 'node:assert';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { Contract, Interface, JsonRpcProvider } from 'ethers';
import { createPublicClient, defineChain, erc20Abi, getAddress, http, parseEventLogs } from 'viem';
import type { Abi, Address, Hash } from 'viem';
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
writeFileSync(join(dir, 'net/upgrades.json'), JSON.stringify([{ slot: 1, contracts: true }]));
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
		rpcUrls: { default: { http: [urls.RPC] } }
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
	await rejects(viem.sendRawTransaction({ serializedTransaction: '0x02f8' }), /quantum/);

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
	await Bun.sleep(1500);
	run('contract', 'call', 'a.kisi', token, 'transfer(address,uint256)', bob, '5', ...api);
	const late = Bun.sleep(20_000).then(() => 'too late');
	same(await Promise.race([seen, late]), [5n, 5n]);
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
