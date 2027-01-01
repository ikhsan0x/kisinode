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

/** A link as the browser opens it, or `null` if it may not be one to click. It is a
 * stranger's text, and `javascript:` would run in this page. */
export function linkToOpen(uri: string): string | null {
	// The browser leaves some of these out, so it would open another host than people read
	if (/[\s\p{C}\p{Z}\\]/u.test(uri)) return null;
	const url = URL.parse(uri);
	// A name or password in front of the host reads like the host
	if (!url || !['https:', 'ipfs:'].includes(url.protocol) || url.username || url.password) return null;
	return url.href;
}
