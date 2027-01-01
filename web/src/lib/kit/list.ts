/** The list of who gets a unique token, and how it is split into transactions. */
import { LONGEST_LINK, MOST_AT_ONCE } from './tokens';

export interface Line {
	/** As the user counts them, with the empty ones. */
	number: number;
	/** Who gets it, as typed. */
	typed: string;
	uri: string;
}

/** One line per token: who gets it, then the link. A spreadsheet separates them with a tab. */
export function splitList(text: string): Line[] {
	return text.split('\n').flatMap((line, i) => {
		if (!line.trim()) return [];
		const [, typed, uri] = /^([^\t,;]*)[\t,;]?(.*)$/.exec(line.trim())!;
		return [{ number: i + 1, typed: typed.trim(), uri: uri.trim() }];
	});
}

/** Why a link cannot be stored. A longer one may not fit into a transaction with others. */
export function linkProblem(uri: string): 'space' | 'long' | null {
	if (/\s/.test(uri)) return 'space';
	return new TextEncoder().encode(uri).length > LONGEST_LINK ? 'long' : null;
}

/** The transactions that it takes, each for at most `MOST_AT_ONCE` of them. */
export function batchesOf<T>(all: T[]): T[][] {
	const batches: T[][] = [];
	for (let i = 0; i < all.length; i += MOST_AT_ONCE) batches.push(all.slice(i, i + MOST_AT_ONCE));
	return batches;
}

/** Whether a link may be one to click. It is a stranger's text, and `javascript:` would run
 * in this page. */
export function canOpen(uri: string): boolean {
	try {
		const { protocol, username } = new URL(uri);
		// A name in front of the host reads like the host
		return ['https:', 'ipfs:'].includes(protocol) && !username;
	} catch {
		return false;
	}
}
