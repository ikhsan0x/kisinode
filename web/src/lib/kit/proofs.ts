/** Proofs, see kips/kip-18.md. What somebody confirms never leaves the device: the chain
 * only gets a hash of it together with a secret, because the hash of a name alone is easy
 * to guess. Whoever should be able to check gets the secret in a link, see `proofLink.ts`. */
import { sha256 } from '@noble/hashes/sha2';
import { bytesToHex, concat, decodeFunctionResult, keccak256, stringToBytes, type Hex } from 'viem';
import { app } from '../app.svelte';
import type { Call } from '../node/types';
import { rpc } from '../rpc';
import { ABIS, encode } from './contracts';
import type { Claim } from './proofLink';

const ABI = ABIS.KisiProofs;
export const NOBODY: Hex = `0x${'0'.repeat(40)}`;
/** People in one transaction. They surely fit, see `a_class_fits_into_one_transaction` in
 * core/tests/kit.rs. */
export const MOST_AT_ONCE = 100;
/** Of a file that is read at once. */
const CHUNK = 4 * 1024 * 1024;

export const topicOf = (text: string): Hex => keccak256(stringToBytes(text.trim()));

/** SHA-256 of a text, calculated on this device. */
export const digest = (text: string): Hex => bytesToHex(sha256(stringToBytes(text.trim().normalize('NFC'))));

/** SHA-256 of a file, piece by piece, so that a large one never is in memory at once. */
export async function fileDigest(file: Blob, progress?: (done: number) => void, signal?: AbortSignal): Promise<Hex> {
	const hash = sha256.create();
	for (let from = 0; from < file.size; from += CHUNK) {
		const chunk = await file.slice(from, from + CHUNK).arrayBuffer();
		signal?.throwIfAborted();
		hash.update(new Uint8Array(chunk));
		progress?.(Math.min(from + CHUNK, file.size) / file.size);
	}
	return bytesToHex(hash.digest());
}

export const newSecret = (): Hex => bytesToHex(crypto.getRandomValues(new Uint8Array(16)));

/** What the chain gets. */
export const seal = (print: Hex, secret: Hex): Hex => keccak256(concat([print, secret]));

export const contentOf = ({ text, print, secret }: Claim): Hex => seal(print ?? digest(text ?? ''), secret);

export type Verdict =
	| { state: 'counts' | 'ended'; issued: number; expires: number }
	| { state: 'revoked'; issued: number; revoked: number }
	/** Nobody has confirmed exactly this. */
	| { state: 'unknown' };

/** What one proof is about, as the contract knows it. */
export interface ProofKey {
	issuer: Hex;
	/** Hash of the topic. */
	topic: Hex;
	subject?: Hex;
	content: Hex;
}

/** Asks the chain about one proof. Fails if nobody can be asked. */
export async function stateOf(key: ProofKey, contract: Hex = app.kit!.proofs): Promise<Verdict> {
	const args = [key.issuer, key.topic, key.subject ?? NOBODY, key.content];
	type Times = { issued: number; expires: number; revoked: number };
	const { issued, expires, revoked } = await read<Times>(contract, 'proofOf', args);
	// Before anything else: something can be taken back that was never issued
	if (revoked !== 0) return { state: 'revoked', issued, revoked };
	if (issued === 0) return { state: 'unknown' };
	// The chain decides by its own clock, and not by the one of this device
	const counts = expires === 0 || (await read<boolean>(contract, 'isValid', args));
	return { state: counts ? 'counts' : 'ended', issued, expires };
}

/** Checks a claim against the chain. Also works without a wallet, then a public node
 * answers. */
export const check = (claim: Claim, contract?: Hex): Promise<Verdict> =>
	stateOf(
		{ issuer: claim.issuer, topic: topicOf(claim.topic), subject: claim.subject, content: contentOf(claim) },
		contract
	);

async function read<T>(contract: Hex, functionName: string, args: unknown[]): Promise<T> {
	const data = await ask(contract, encode(ABI, functionName, args));
	return decodeFunctionResult({ abi: ABI, functionName, data }) as T;
}

/** How long a question waits for the own node, which has just started. */
const PATIENCE_MS = 10_000;

/** A read of a contract. A wallet has a node of its own, and never takes the word of a
 * server, neither for a proof nor for a name. Only pages without a wallet ask a public one. */
export async function ask(to: string, data: Hex): Promise<Hex> {
	if (!app.status) return rpc.ask<Hex>('eth_call', { to, data }, 'latest');
	for (const end = Date.now() + PATIENCE_MS; app.status.syncing || app.status.peers === 0; ) {
		if (Date.now() > end) throw new Error('the own node is not ready');
		await new Promise((resolve) => setTimeout(resolve, 250));
	}
	const answer = await app.call('read', to, data);
	if (!answer.success || !answer.output) throw new Error('the contract does not answer');
	return `0x${answer.output}`;
}

/** What names one proof and no other, for lists and links. Anybody can issue the same content. */
export const idOf = ({ issuer, topic, subject, content }: ProofKey): Hex =>
	keccak256(concat([issuer, topic, subject ?? NOBODY, content]));

export interface NewProof {
	subject?: Hex;
	/** From `contentOf`. */
	content: Hex;
}

/** Confirms all of them, and tells everybody what the topic means. `expires` is a Unix
 * time, or 0 for no end. */
export function issueCalls(proofs: NewProof[], topic: string, expires: number, isNewTopic: boolean): Call[] {
	const to = app.kit!.proofs;
	const args = [topicOf(topic), proofs.map(({ subject }) => subject ?? NOBODY), proofs.map(({ content }) => content), expires];
	const issue = { to, input: encode(ABI, 'issueMany', args) };
	return isNewTopic ? [{ to, input: encode(ABI, 'describe', [topic.trim()]) }, issue] : [issue];
}

/** Takes one back, for good. */
export const revokeCall = ({ topic, subject, content }: Omit<ProofKey, 'issuer'>): Call => ({
	to: app.kit!.proofs,
	input: encode(ABI, 'revoke', [topic, subject ?? NOBODY, content])
});
