/** The page is part of the address, so that going back and reloading work. */
export const PAGES = ['overview', 'stake', 'week', 'server', 'settings'] as const;
export type PageName = (typeof PAGES)[number];

const read = (): PageName => PAGES.find((name) => `#${name}` === location.hash) ?? 'overview';

class Page {
	name = $state(read());

	constructor() {
		addEventListener('hashchange', () => {
			this.name = read();
			scrollTo(0, 0);
		});
	}
}

export const page = new Page();
