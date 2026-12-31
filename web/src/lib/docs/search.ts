/** Search over the pages of the documentation, entirely in the browser. */

export interface Indexed {
	url: string;
	title: string;
	sections: (readonly [id: string, heading: string, text: string])[];
}

export interface Result {
	url: string;
	title: string;
	heading: string;
	/** Around the first word that was found, in parts, so that it can be marked. */
	snippet: { text: string; hit: boolean }[];
}

/** Without accents and capitals. `at` says where each character was in the text before. */
export function fold(text: string): { folded: string; at: number[] } {
	let folded = '';
	const at: number[] = [];
	let index = 0;
	for (const character of text) {
		const plain = character.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
		for (let i = 0; i < plain.length; i++) at.push(index);
		folded += plain;
		index += character.length;
	}
	at.push(text.length);
	return { folded, at };
}

interface Prepared {
	url: string;
	title: string;
	heading: string;
	text: string;
	in: { title: string; heading: string; text: string };
}

export function prepare(index: Indexed[]): Prepared[] {
	return index.flatMap(({ url, title, sections }) =>
		sections.map(([id, heading, text]) => ({
			url: id ? `${url}#${id}` : url,
			title,
			heading,
			text,
			in: { title: fold(title).folded, heading: fold(heading).folded, text: fold(text).folded }
		}))
	);
}

/** More for the start of a word, since that is what people usually type. */
function weight(text: string, term: string, most: number): number {
	const found = text.indexOf(term);
	if (found < 0) return 0;
	return new RegExp(`(^|[^\\p{L}\\p{N}])${term.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}`, 'u').test(text)
		? most
		: most / 2;
}

function around(text: string, terms: string[]): Result['snippet'] {
	const { folded, at } = fold(text);
	const hits: [number, number][] = [];
	for (const term of terms) {
		for (let i = folded.indexOf(term); i >= 0; i = folded.indexOf(term, i + term.length)) {
			hits.push([at[i], at[i + term.length]]);
		}
	}
	hits.sort((a, b) => a[0] - b[0]);
	let start = Math.max(0, (hits[0]?.[0] ?? 0) - 40);
	if (start > 0) start = text.indexOf(' ', start) + 1;
	const end = Math.min(text.length, start + 130);
	const parts: Result['snippet'] = [];
	let done = start;
	for (const [from, to] of hits) {
		if (from < done || to > end) continue;
		if (from > done) parts.push({ text: text.slice(done, from), hit: false });
		parts.push({ text: text.slice(from, to), hit: true });
		done = to;
	}
	if (done < end) parts.push({ text: text.slice(done, end), hit: false });
	if (start > 0) parts.unshift({ text: '…', hit: false });
	if (end < text.length) parts.push({ text: '…', hit: false });
	return parts;
}

/** Every word has to be somewhere in the title, the heading or the text of one section. */
export function search(sections: Prepared[], query: string, limit = 20): Result[] {
	const terms = fold(query).folded.split(/\s+/).filter(Boolean);
	if (terms.length === 0) return [];
	const scored = sections.flatMap((section) => {
		let score = 0;
		let here = false;
		for (const term of terms) {
			const title = weight(section.in.title, term, 12);
			const heading = weight(section.in.heading, term, 8);
			const text = weight(section.in.text, term, 2);
			if (!title && !heading && !text) return [];
			here ||= heading + text > 0;
			// The title counts fully only for the top of the page, or it would list every section
			score += (section.heading ? title / 4 : title) + heading + text;
			if (text) score += Math.min(5, section.in.text.split(term).length - 1) / 5;
		}
		// A match of the title alone leads to the top of its page only
		return here || !section.heading ? [{ section, score }] : [];
	});
	return scored
		.sort((a, b) => b.score - a.score)
		.slice(0, limit)
		.map(({ section }) => ({
			url: section.url,
			title: section.title,
			heading: section.heading,
			snippet: around(section.text, terms)
		}));
}
