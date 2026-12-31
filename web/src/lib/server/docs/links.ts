/** Rewrites the links between Markdown files into links of the website. A link that leads
 * nowhere stops the build. */
import { posix } from 'node:path';

export interface World {
	/** The website, which documents may name in full. */
	site: string;
	/** The address of the page that shows this file of the repository, if there is one. */
	page: (file: string) => string | undefined;
	/** What a path of the repository is. */
	kind: (path: string) => 'file' | 'directory' | undefined;
	/** Ids of the headings of a Markdown file. */
	anchors: (file: string) => string[];
	/** Whether the website has this address, apart from the documentation. */
	route: (path: string) => boolean;
	github: (path: string, directory: boolean) => string;
}

export function resolveLink(href: string, from: string, world: World): string {
	const fail = (why: string): never => {
		throw new Error(`${from} links to ${href}, but ${why}`);
	};
	const checked = (file: string, anchor: string | undefined) => {
		if (anchor !== undefined && file.endsWith('.md') && !world.anchors(file).includes(decodeURIComponent(anchor))) {
			fail(`${file} has no heading for #${anchor}`);
		}
		return anchor === undefined ? '' : `#${anchor}`;
	};

	const own = href === world.site || href.startsWith(`${world.site}/`);
	if (!own && /^[a-z][a-z0-9+.-]*:/i.test(href)) {
		if (!/^(https?|mailto):/i.test(href)) fail('only web and mail addresses are allowed');
		return href;
	}
	const [target, anchor] = (own ? href.slice(world.site.length) || '/' : href).split('#');
	if (own || target.startsWith('/')) {
		if (!world.route(target.split('?')[0])) fail('the website has no such page');
		return anchor === undefined ? target : `${target}#${anchor}`;
	}
	if (!target) return checked(from, anchor);

	let path = posix.normalize(posix.join(posix.dirname(from), decodeURIComponent(target))).replace(/\/$/, '');
	if (path.startsWith('..')) fail('it leaves the repository');
	const kind = world.kind(path) ?? fail('there is no such file');
	// GitHub shows the README of a folder, and so do we
	const readme = `${path}/README.md`;
	if (kind === 'directory' && world.page(readme)) path = readme;
	const page = world.page(path);
	const suffix = checked(path, anchor);
	return (page ?? world.github(path, kind === 'directory')) + suffix;
}
