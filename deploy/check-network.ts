/**
 * Looks whether the public network is healthy: new blocks, all validators, two servers
 * that agree, and exactly as many KISI as there should be. Only reads. Prints what is
 * wrong and ends with 1 then.
 *
 *   bun deploy/check-network.ts
 *
 * What to do about a problem is in docs/INCIDENTS.md.
 */
const RPC = process.env.RPC ?? 'https://rpc.kevincode.space';
const SITE = process.env.SITE ?? 'https://kisinode.kevincode.space';
/** The ones that belong to the project. Others come and go as they like. */
const SERVERS = 4;
/** Validators check in once per hour, which makes a block. */
const LONGEST_SILENCE = 2 * 3_600;

interface Block {
	height: string;
	hash: string;
	time: string;
	accounts: { address: string; balance: string }[];
}
interface Validators {
	emitted: string;
	nextPeriod: string;
	periodSeconds: string;
	validators: { name: string; stake: string; isPresent: boolean; votesPercent: number }[];
}

const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

async function ask<T>(method: string, ...params: unknown[]): Promise<T> {
	for (let attempt = 1; ; attempt++) {
		try {
			const response = await fetch(RPC, {
				method: 'POST',
				headers: { 'content-type': 'application/json' },
				body: JSON.stringify({ jsonrpc: '2.0', id: 1, method, params }),
				signal: AbortSignal.timeout(20_000)
			});
			const { result, error } = (await response.json()) as { result: T; error?: { message: string } };
			if (error) throw new Error(error.message);
			return result;
		} catch (error) {
			if (attempt === 6) throw new Error(`${method}: ${(error as Error).message}`);
			// The server only takes so many requests per visitor
			await pause(attempt * 3_000);
		}
	}
}

/** Answers for many, but only a few at the same time. */
async function each<T, R>(items: T[], one: (item: T) => Promise<R>): Promise<R[]> {
	const results = new Array<R>(items.length);
	let next = 0;
	const work = async () => {
		for (let i = next++; i < items.length; i = next++) results[i] = await one(items[i]);
	};
	await Promise.all(Array.from({ length: 6 }, work));
	return results;
}

const problems: string[] = [];
const now = Date.now() / 1000;
const newest = await ask<Block>('kisi_getBlock', 'latest');
const silence = now - Number(newest.time);
if (silence > LONGEST_SILENCE) problems.push(`no block for ${Math.round(silence / 60)} minutes`);

const { validators, nextPeriod, periodSeconds } = await ask<Validators>('kisi_getValidators');
const voting = validators.filter(({ votesPercent }) => votesPercent > 0);
const absent = voting.filter(({ isPresent }) => !isPresent);
if (voting.length < SERVERS) problems.push(`only ${voting.length} validators vote`);
// They check in during the second half of a period. Some minutes for the last one
const passed = 1 - (Number(nextPeriod) - now) / Number(periodSeconds);
if (passed > 0.75 && absent.length > 0) problems.push(`absent: ${absent.map(({ name }) => name).join(', ')}`);

// The website only answers if RPC and KisiScan agree about a block
const genesis = (await ask<{ network: string }>('kisi_getCheckpoint')).network.replace(/^0x/, '');
const checkpoint = await fetch(`${SITE}/api/checkpoint?network=${genesis}`).catch(() => undefined);
if (!checkpoint?.ok) problems.push('RPC and KisiScan do not agree, or one of them is offline');

/** All KISI minus those that should exist. `undefined` if a block came in between. */
async function count(): Promise<bigint | undefined> {
	const height = Number(await ask<string>('eth_blockNumber'));
	const blocks = await each([...Array(height + 1).keys()], (n) =>
		ask<Block>('kisi_getBlock', `0x${n.toString(16)}`)
	);
	const balances = new Map<string, bigint>();
	for (const { accounts } of blocks) {
		for (const { address, balance } of accounts) balances.set(address, BigInt(balance));
	}
	const sum = (amounts: Iterable<bigint | string>) => [...amounts].reduce<bigint>((all, one) => all + BigInt(one), 0n);
	const stakers = await each([...balances.keys()], (address) =>
		ask<{ unbonding: { amount: string }[] }>('kisi_getStaker', address)
	);
	const { emitted, validators } = await ask<Validators>('kisi_getValidators');
	if (Number(await ask<string>('eth_blockNumber')) !== height) return undefined;
	const exist =
		sum(balances.values()) +
		sum(validators.map(({ stake }) => stake)) +
		sum(stakers.flatMap(({ unbonding }) => unbonding.map(({ amount }) => amount)));
	return exist - sum(blocks[0].accounts.map(({ balance }) => balance)) - BigInt(emitted);
}

let difference: bigint | undefined;
for (let attempt = 0; attempt < 5 && difference === undefined; attempt++) difference = await count();
if (difference === undefined) problems.push('could not count all KISI, because blocks came too fast');
else if (difference > 0n) problems.push(`there are ${difference} units of KISI too many`);

console.log(`block ${Number(newest.height)}, ${Math.round(silence / 60)} minutes old`);
console.log(`${voting.length} validators vote, ${voting.length - absent.length} of them have checked in`);
// Contracts can destroy KISI, so fewer are possible
console.log(`KISI compared with genesis and rewards: ${difference} units`);
for (const problem of problems) console.log(`PROBLEM: ${problem}`);
if (problems.length === 0) console.log('everything is fine');
process.exit(problems.length === 0 ? 0 : 1);
