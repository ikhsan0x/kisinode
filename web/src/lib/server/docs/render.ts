/** Turns one Markdown file of the documentation into HTML. Runs only while the site is built,
 * so the parser never reaches a browser. */
import { Marked, Renderer, type Token, type Tokens } from 'marked';

export interface Heading {
	depth: number;
	id: string;
	text: string;
}

/** What the search knows about one part of a page. The part before the first heading below
 * the title has no id. */
export interface Section {
	id: string;
	heading: string;
	text: string;
}

export interface Rendered {
	html: string;
	title: string;
	/** The first paragraph, for search engines. */
	description: string;
	headings: Heading[];
	sections: Section[];
}

export interface Options {
	/** Gives the address of a link on the website, or throws if it leads nowhere. */
	link?: (href: string) => string;
	copy?: string;
}

const ESCAPES: Record<string, string> = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
export const escape = (text: string) => text.replace(/[&<>"']/g, (c) => ESCAPES[c]);

const unescape = (text: string) =>
	text.replace(/&(amp|lt|gt|quot|#39);/g, (_, name) => ({ amp: '&', lt: '<', gt: '>', quot: '"', '#39': "'" })[name as 'amp']);

/** Ids like the ones of GitHub, so that a link with an anchor works on both. */
export function slugger(): (text: string) => string {
	const used = new Map<string, number>();
	return (text) => {
		const base = text
			.toLowerCase()
			.replace(/[^\p{L}\p{M}\p{N}\p{Pc} -]/gu, '')
			.replace(/ /g, '-');
		let id = base;
		while (used.has(id)) {
			const next = used.get(base)! + 1;
			used.set(base, next);
			id = `${base}-${next}`;
		}
		used.set(id, 0);
		return id;
	};
}

/** The words of tokens, without any of the marks around them. */
function plain(tokens: Token[]): string {
	return tokens
		.map((token) => {
			if (token.type === 'list') return (token as Tokens.List).items.map((item) => plain(item.tokens)).join(' ');
			if (token.type === 'table') {
				const { header, rows } = token as Tokens.Table;
				return [header, ...rows].map((row) => row.map((cell) => plain(cell.tokens)).join(' ')).join(' ');
			}
			if (token.type === 'br' || token.type === 'space') return ' ';
			if ('tokens' in token && token.tokens) return plain(token.tokens);
			return 'text' in token ? unescape(token.text) : '';
		})
		.join('');
}

const tidy = (text: string) => text.replace(/\s+/g, ' ').trim();

export function render(source: string, options: Options = {}): Rendered {
	const slug = slugger();
	const headings: Heading[] = [];
	const marked = new Marked({ gfm: true });
	marked.use({
		// Raw HTML is read as text, and so shown as it is written
		tokenizer: { html: () => undefined, tag: () => undefined },
		renderer: {
			heading({ tokens, depth }) {
				const text = tidy(plain(tokens));
				const id = slug(text);
				headings.push({ depth, id, text });
				const self = depth === 1 ? '' : `<a class="self" href="#${id}" aria-label="${escape(text)}">#</a>`;
				return `<h${depth} id="${id}">${this.parser.parseInline(tokens)}${self}</h${depth}>\n`;
			},
			code({ text }) {
				const button = `<button type="button" data-copy>${escape(options.copy ?? 'Copy')}</button>`;
				return `<div class="code"><pre tabindex="0"><code>${escape(text)}</code></pre>${button}</div>\n`;
			},
			table(token) {
				// Scrolls in its own box, so that the page never gets wider than the screen
				return `<div class="table" tabindex="0">${Renderer.prototype.table.call(this, token)}</div>\n`;
			},
			image({ href }) {
				throw new Error(`the documentation shows no images, but has ${href}`);
			}
		}
	});

	const tokens = marked.lexer(source);
	const link = options.link;
	if (link) {
		marked.walkTokens(tokens, (token) => {
			if (token.type === 'link') token.href = link(token.href);
		});
	}
	const html = marked.parser(tokens);

	const sections: Section[] = [{ id: '', heading: '', text: '' }];
	const ids = slugger();
	let description = '';
	for (const token of tokens) {
		if (token.type === 'heading') {
			const text = tidy(plain(token.tokens ?? []));
			const id = ids(text);
			if (token.depth > 1) sections.push({ id, heading: text, text: '' });
			continue;
		}
		const text = tidy(plain([token]));
		if (!description && token.type === 'paragraph') description = text;
		if (text) sections.at(-1)!.text += `${sections.at(-1)!.text ? ' ' : ''}${text}`;
	}
	if (description.length > 160) description = `${description.slice(0, 157).replace(/\s+\S*$/, '')}…`;

	return { html, title: headings.find(({ depth }) => depth === 1)?.text ?? '', description, headings, sections };
}

/** The lines between `---` at the top of a KIP. */
export function frontMatter(source: string): { fields: Record<string, string>; body: string } {
	const found = /^---\n([\s\S]*?)\n---\n/.exec(source);
	if (!found) return { fields: {}, body: source };
	const fields = Object.fromEntries(
		found[1].split('\n').map((line) => {
			const [name, ...value] = line.split(':');
			return [name.trim(), value.join(':').trim()];
		})
	);
	return { fields, body: source.slice(found[0].length) };
}
