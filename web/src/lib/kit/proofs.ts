/** Proofs, see kips/kip-18.md. What somebody confirms never leaves the device: the chain
 * only gets a hash of it together with a secret, because the hash of a name alone is easy
 * to guess. Whoever should be able to check gets the secret in a link. */
import { decodeFunctionResult, encodeAbiParameters, keccak256, stringToBytes, type Hex } from 'viem';
import { app } from '../app.svelte';
import type { Call } from '../node/types';
import { rpc } from '../rpc';
import { ABIS, encode, randomWord } from './contracts';

const ABI = ABIS.KisiProofs;
const NOBODY: Hex = `0x${'0'.repeat(40)}`;
/** People in one transaction. They surely fit, see `a_class_fits_into_one_transaction` in
 * core/tests/kit.rs. */
export const MOST_AT_ONCE = 100;

export const topicOf = (text: string): Hex => keccak256(stringToBytes(text.trim()));

/** SHA-256 of a file or a text, calculated on this device. */
export async function digest(content: BufferSource | string): Promise<Hex> {
	const bytes = typeof content === 'string' ? stringToBytes(content.trim().normalize('NFC')) : content;
	const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes as BufferSource));
	return `0x${[...hash].map((byte) => byte.toString(16).padStart(2, '0')).join('')}`;
}

/** What the chain gets. */
export const seal = (digest: Hex, secret: Hex): Hex =>
	keccak256(encodeAbiParameters([{ type: 'bytes32' }, { type: 'bytes32' }], [digest, secret]));

export const newSecret = randomWord;

/** Everything that somebody needs to check a proof. */
export interface Claim {
	issuer: Hex;
	/** Such as `Ijazah SMA 2027`. */
	topic: string;
	/** Whom it is about. Missing if it is only about a document. */
	subject?: Hex;
	secret: Hex;
	/** What was confirmed, as text. Missing if it was a file, which the other one needs. */
	text?: string;
	/** Name of that file, as a hint. */
	file?: string;
}

const IS_ADDRESS = /^0x[0-9a-f]{40}$/i;
const IS_WORD = /^0x[0-9a-f]{64}$/i;
const LONGEST_TEXT = 2_000;

/** The part after `#` stays in the browser and never reaches a server. */
export function linkOf({ issuer, topic, subject, secret, text, file }: Claim, page: string): string {
	const parts = new URLSearchParams({ i: issuer, t: topic, k: secret });
	if (subject) parts.set('s', subject);
	if (text !== undefined) parts.set('d', text);
	if (file !== undefined) parts.set('f', file);
	return `${page}#${parts}`;
}

/** `null` if the link is damaged or not one of these. */
export function readLink(hash: string): Claim | null {
	const parts = new URLSearchParams(hash.replace(/^#/, ''));
	const [issuer, topic, secret] = ['i', 't', 'k'].map((name) => parts.get(name) ?? '');
	const [subject, text, file] = ['s', 'd', 'f'].map((name) => parts.get(name) ?? undefined);
	if (!IS_ADDRESS.test(issuer) || !IS_WORD.test(secret) || !topic.trim()) return null;
	if (subject !== undefined && !IS_ADDRESS.test(subject)) return null;
	if ([topic, text ?? '', file ?? ''].some((part) => part.length > LONGEST_TEXT)) return null;
	return { issuer: issuer as Hex, topic, secret: secret as Hex, subject: subject as Hex | undefined, text, file };
}

export type Verdict =
	| { state: 'counts'; issued: number; expires: number }
	| { state: 'ended'; issued: number; expires: number }
	| { state: 'revoked'; revoked: number }
	/** Nobody has confirmed exactly this. */
	| { state: 'unknown' };

/** Checks a claim against the chain. Also works without a wallet, then a public node
 * answers. `document` is the file, if the claim does not have its own text. */
export async function check(claim: Claim, document?: BufferSource): Promise<Verdict> {
	const content = claim.text ?? document;
	if (content === undefined) throw new Error('needs_document');
	const sealed = seal(await digest(content), claim.secret);
	const args = [claim.issuer, topicOf(claim.topic), claim.subject ?? NOBODY, sealed];
	const data = encode(ABI, 'proofOf', args);
	const output = await ask(app.kit!.proofs, data);
	type Times = { issued: number; expires: number; revoked: number };
	const { issued, expires, revoked } = decodeFunctionResult({ abi: ABI, functionName: 'proofOf', data: output }) as Times;
	// Before anything else: something can be taken back that was never issued
	if (revoked !== 0) return { state: 'revoked', revoked };
	if (issued === 0) return { state: 'unknown' };
	const state = expires !== 0 && Date.now() / 1000 > expires ? 'ended' : 'counts';
	return { state, issued, expires };
}

async function ask(to: Hex, data: Hex): Promise<Hex> {
	// The own node, once it has caught up
	if (app.status && !app.status.syncing) {
		const { success, output } = await app.call('read', to, data);
		if (success && output) return `0x${output}`;
	}
	return rpc.ask<Hex>('eth_call', { to, data }, 'latest');
}

export interface NewProof {
	subject?: Hex;
	/** From `seal`. */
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
export const revokeCall = (topic: string, subject: Hex | undefined, content: Hex): Call => ({
	to: app.kit!.proofs,
	input: encode(ABI, 'revoke', [topicOf(topic), subject ?? NOBODY, content])
});
