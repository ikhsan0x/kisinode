/** What the token limit of a session really covers, so that the wallet promises no more. */
import type { Permissions } from './node/types';

export type Target = Permissions['targets'][number];

/**
 * The functions whose amounts the network subtracts from the token limit: `TRANSFER`,
 * `TRANSFER_FROM`, `APPROVE` and `INCREASE_ALLOWANCE` of `Session::check` in
 * core/src/session.rs. This is the only list of them in the web code.
 */
const COUNTED: readonly string[] = ['a9059cbb', '23b872dd', '095ea7b3', '39509351'];

/** Whether the token limit covers the function with this selector, written without 0x. */
export const isCounted = (selector: string): boolean => COUNTED.includes(selector);

/** The functions for which this entry is the one that counts: the network takes the first
 * entry that names both the contract and the function. */
export function ownFunctions(targets: Target[], index: number): string[] {
	const { contract, functions } = targets[index];
	const before = targets.slice(0, index).filter((target) => target.contract === contract);
	return functions.filter((name) => !before.some((target) => target.functions.includes(name)));
}

/** What a screen has to say about the tokens of one target. */
export function limitOf(
	targets: Target[],
	index: number,
	movesTokens: (selector: string) => boolean,
	/** Whether the contract is a token, as far as anybody knows. */
	isToken = false
): { all: boolean; limit: string | null; uncounted: string[] } {
	const { tokens } = targets[index];
	const own = ownFunctions(targets, index);
	// Every function of a token may move some, such as `multicall`, whatever its name is
	if (tokens === null) {
		return { all: own.some(movesTokens) || (isToken && own.length > 0), limit: null, uncounted: [] };
	}
	return {
		all: false,
		// Only next to a function that the limit holds back
		limit: own.some(isCounted) ? tokens : null,
		uncounted: own.filter((name) => !isCounted(name))
	};
}

/** A request that a screen could not show truly. The message is for the website. */
export class Refused extends Error {}

/** The targets that a website asks for, in one spelling, so that what is shown is what is
 * signed. `toKisi` does the same for an address. */
export async function readTargets(targets: unknown, toKisi: (address: string) => Promise<string>): Promise<Target[]> {
	const digits = (text: unknown, form: RegExp): string => {
		if (typeof text !== 'string' || !form.test(text)) throw new Error('this is not hexadecimal');
		return text.toLowerCase();
	};
	const read = (targets as any[]).map(async ({ contract, functions, tokens }) => ({
		contract: await toKisi(contract),
		functions: (functions as unknown[]).map((name) => digits(name, /^(0x)?[0-9a-f]{8}$/i).replace(/^0x/, '')),
		// Without 0x it would be read as a decimal number here, and not in the transaction
		tokens: tokens === undefined || tokens === null ? null : digits(tokens, /^0x[0-9a-f]{1,64}$/i)
	}));
	const all = await Promise.all(read);
	// The network takes the first of them, so a later limit could look like one and be none
	if (new Set(all.map(({ contract }) => contract)).size < all.length) {
		throw new Refused('the targets name the same contract twice, use one for each');
	}
	return all;
}
