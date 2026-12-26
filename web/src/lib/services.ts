/** Reads the own scheduled calls and random number requests from the own node, see
 * kips/kip-11.md and kips/kip-12.md. */
import { decodeFunctionResult, encodeFunctionData, type Abi, type Hex } from 'viem';
import schedulerBuild from '../../../contracts/build/KisiScheduler.json';
import vrfBuild from '../../../contracts/build/KisiVrf.json';
import { app } from './app.svelte';
import { fromUnits, toUnits } from './format';
import { hexOf } from './nameService';
import { KISI_SCHEDULER, KISI_VRF } from './system';

export const SCHEDULER_ABI = schedulerBuild.abi as Abi;
export const VRF_ABI = vrfBuild.abi as Abi;

async function read(to: string, abi: Abi, functionName: string, args: readonly unknown[] = []) {
	const input = encodeFunctionData({ abi, functionName, args });
	const answer = await app.call('read', to, input);
	if (!answer.success) throw new Error('refused');
	return decodeFunctionResult({ abi, functionName, data: `0x${answer.output}` });
}

export const schedulerCall = (functionName: string, args: readonly unknown[]): Hex =>
	encodeFunctionData({ abi: SCHEDULER_ABI, functionName, args });

export interface Job {
	id: bigint;
	target: string;
	data: Hex;
	/** In KISI, like the next ones. */
	value: string;
	deposit: string;
	/** Highest possible price of one call, with the value. */
	cost: string;
	gasLimit: number;
	/** Seconds, or zero for a single call. */
	interval: number;
	/** Calls that are left, or zero for no end. */
	runs: number;
	/** Unix time in seconds. */
	nextTime: number;
	failures: number;
	paused: boolean;
}

interface JobView {
	target: string;
	data: Hex;
	value: bigint;
	gasLimit: number;
	interval: number;
	runs: number;
	nextTime: bigint;
	deposit: bigint;
	failures: number;
	paused: boolean;
}

async function readJob(id: bigint): Promise<Job> {
	const [job, cost] = (await Promise.all([
		read(KISI_SCHEDULER, SCHEDULER_ABI, 'job', [id]),
		read(KISI_SCHEDULER, SCHEDULER_ABI, 'runCost', [id])
	])) as [JobView, bigint];
	return {
		id,
		target: (await app.call('readAddress', job.target)).address,
		data: job.data,
		value: fromUnits(job.value),
		deposit: fromUnits(job.deposit),
		cost: fromUnits(cost),
		gasLimit: job.gasLimit,
		interval: job.interval,
		runs: job.runs,
		nextTime: Number(job.nextTime),
		failures: job.failures,
		paused: job.paused
	};
}

/** Jobs of this wallet that are not over. It can have 100 at most. */
export async function myJobs(): Promise<Job[]> {
	const owner = await hexOf(app.address);
	const ids = (await read(KISI_SCHEDULER, SCHEDULER_ABI, 'jobsOf', [owner, 0n, 100n])) as bigint[];
	return Promise.all(ids.map(readJob));
}

/** What is left of jobs that are over, waiting to be claimed. In KISI. */
export async function leftOver(): Promise<string> {
	const owner = await hexOf(app.address);
	return fromUnits((await read(KISI_SCHEDULER, SCHEDULER_ABI, 'refunds', [owner])) as bigint);
}

/** Highest price of one call, as the contract computes it, before the job exists. */
export function highestCost(gasLimit: number, dataBytes: number, baseFee: string): bigint {
	const gas = (BigInt(gasLimit) * 64n) / 63n + 1_200_000n + 400n * BigInt(dataBytes) + 800_000n;
	return gas * toUnits(baseFee);
}

/** Enough for a callback that writes one new slot. */
export const CALLBACK_GAS = 300_000;

/** The price of one number with that much gas for the callback, and how many requests
 * wait. */
export async function randomState(): Promise<{ price: string; waiting: number }> {
	const [price, waiting] = await Promise.all([
		read(KISI_VRF, VRF_ABI, 'requestPrice', [1, CALLBACK_GAS]),
		read(KISI_VRF, VRF_ABI, 'waiting')
	]);
	return { price: fromUnits(price as bigint), waiting: Number(waiting) };
}

export interface RandomRequest {
	requester: string;
	height: number;
	words: number;
	gas: number;
	price: string;
}

/** `null` if the request does not wait. */
export async function randomRequest(id: bigint): Promise<RandomRequest | null> {
	const [requester, height, words, gas, price] = (await read(KISI_VRF, VRF_ABI, 'getRequest', [
		id
	])) as [string, bigint, number, number, bigint];
	if (/^0x0{40}$/.test(requester)) return null;
	return {
		requester: (await app.call('readAddress', requester)).address,
		height: Number(height),
		words,
		gas,
		price: fromUnits(price)
	};
}
