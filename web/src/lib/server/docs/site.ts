/** The pages of the documentation, read from the Markdown files of the repository while the
 * website is built. */
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { docsPath } from '../../docs/paths.ts';
import { docs as texts } from '../../docs/texts.ts';
import type { SettingsLanguage } from '../../settings.svelte';
import { source } from '../../source.ts';
import { resolveLink, type World } from './links.ts';
import { escape, frontMatter, render, type Heading, type Rendered, type Section } from './render.ts';

export const SITE = 'https://kisinode.kevincode.space';
/** The build and the tests both run in `web/`. */
const ROOT = resolve(process.cwd(), '..');

export const GUIDES = ['', 'wallet', 'send', 'names', 'staking', 'validator', 'server', 'shared', 'proofs', 'contracts', 'node', 'questions'];
const SPECS: [slug: string, file: string][] = [
	['spec/consensus', 'docs/CONSENSUS.md'],
	['spec/staking', 'docs/STAKING.md'],
	['spec/contracts', 'docs/CONTRACTS.md'],
	['spec/dapps', 'docs/DAPPS.md'],
	['spec/sdk', 'sdk/README.md'],
	['spec/benchmark', 'docs/BENCHMARK.md'],
	['spec/audit', 'docs/AUDIT.md'],
	['spec/incidents', 'docs/INCIDENTS.md']
];

export type Group = 'guides' | 'specs' | 'kips';

interface Entry {
	slug: string;
	file: string;
	group: Group;
	/** Only the guides are translated. */
	language: SettingsLanguage;
}

const read = (file: string) => readFileSync(join(ROOT, file), 'utf8').replace(/\r\n/g, '\n');

export function entries(language: SettingsLanguage): Entry[] {
	const kips = readdirSync(join(ROOT, 'kips'))
		.map((name) => /^kip-(\d+)\.md$/.exec(name)?.[1])
		.filter((number) => number !== undefined)
		.sort((a, b) => Number(a) - Number(b));
	return [
		...GUIDES.map((slug) => ({
			slug,
			file: `docs/guide/${language}/${slug || 'index'}.md`,
			group: 'guides' as const,
			language
		})),
		...SPECS.map(([slug, file]) => ({ slug, file, group: 'specs' as const, language: 'en' as const })),
		{ slug: 'kips', file: 'kips/README.md', group: 'kips', language: 'en' },
		...kips.map((n) => ({ slug: `kips/kip-${n}`, file: `kips/kip-${n}.md`, group: 'kips' as const, language: 'en' as const }))
	];
}

const anchors = new Map<string, string[]>();

function world(language: SettingsLanguage): World {
	const pages = new Map(entries(language).map(({ file, slug }) => [file, docsPath(language, slug)]));
	const routes = join(ROOT, 'web/src/routes');
	return {
		site: SITE,
		page: (file) => pages.get(file),
		kind: (path) => {
			const found = join(ROOT, path);
			return existsSync(found) ? (statSync(found).isDirectory() ? 'directory' : 'file') : undefined;
		},
		anchors: (file) => {
			let found = anchors.get(file);
			if (!found) {
				found = render(frontMatter(read(file)).body).headings.map(({ id }) => id);
				anchors.set(file, found);
			}
			return found;
		},
		route: (path) =>
			path === '/' ||
			existsSync(join(routes, path, '+page.svelte')) ||
			existsSync(join(ROOT, 'web/static', path)),
		github: source
	};
}

export interface Page {
	slug: string;
	group: Group;
	title: string;
	description: string;
	/** Whether the text is in the language of the website around it. */
	translated: boolean;
	html: string;
	toc: Heading[];
	sections: Section[];
	github: string;
}

/** `KIP-12: Scheduled calls`, with the fields above it. */
function kip(fields: Record<string, string>, body: string, options: Parameters<typeof render>[1]): Rendered {
	const title = `KIP-${fields.kip}: ${fields.title}`;
	const rendered = render(body, options);
	const names = { kind: 'Kind', status: 'Status', created: 'Created', requires: 'Requires' };
	const requires = (value: string) =>
		value
			.split(',')
			.map((n) => `<a href="${escape(options!.link!(`kip-${n.trim()}.md`))}">KIP-${escape(n.trim())}</a>`)
			.join(', ');
	const facts = Object.entries(names)
		.filter(([field]) => fields[field])
		.map(([field, name]) => {
			const value = field === 'requires' ? requires(fields[field]) : escape(fields[field]);
			return `<div><dt>${name}</dt><dd>${value}</dd></div>`;
		});
	const [first, ...rest] = rendered.sections;
	return {
		...rendered,
		title,
		html: `<h1>${escape(title)}</h1>\n<dl class="facts">${facts.join('')}</dl>\n${rendered.html}`,
		sections: [{ ...first, text: `${fields.kind} ${fields.status} ${first.text}`.trim() }, ...rest]
	};
}

const built = new Map<SettingsLanguage, Page[]>();

/** All pages in the order of the menu. */
export function pages(language: SettingsLanguage): Page[] {
	let found = built.get(language);
	if (found) return found;
	const links = world(language);
	found = entries(language).map(({ slug, file, group, language: written }) => {
		const options = { link: (href: string) => resolveLink(href, file, links), copy: texts[written].copy };
		const { fields, body } = frontMatter(read(file));
		const rendered = fields.kip ? kip(fields, body, options) : render(body, options);
		if (!rendered.title) throw new Error(`${file} has no title`);
		return {
			slug,
			group,
			title: rendered.title,
			description: rendered.description,
			translated: written === language,
			html: rendered.html,
			toc: rendered.headings.filter(({ depth }) => depth === 2 || depth === 3),
			sections: rendered.sections,
			github: source(file)
		};
	});
	built.set(language, found);
	return found;
}

export const menu = (language: SettingsLanguage) =>
	pages(language).map(({ slug, group, title }) => ({
		slug,
		group,
		title: slug === 'kips' ? texts[language].allKips : title
	}));

/** One page, with its neighbours in the menu. */
export function page(language: SettingsLanguage, slug: string) {
	const all = pages(language);
	const at = all.findIndex((entry) => entry.slug === slug);
	if (at < 0) return undefined;
	const near = (entry?: Page) => entry && { slug: entry.slug, title: entry.slug === 'kips' ? texts[language].allKips : entry.title };
	const { sections: _, ...rest } = all[at];
	return { ...rest, previous: near(all[at - 1]), next: near(all[at + 1]) };
}

export const searchIndex = (language: SettingsLanguage) =>
	pages(language).map(({ slug, title, sections }) => ({
		url: docsPath(language, slug),
		title,
		sections: sections.map(({ id, heading, text }) => [id, heading, text] as const)
	}));
