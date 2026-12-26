/** Preferences of the user. They stay in this browser. */
import type { Abi } from 'viem';

export interface Contact {
	name: string;
	address: string;
}

/** A contract that the user knows more about than the network does. */
export interface SavedContract {
	address: string;
	name: string;
	/** What it can do. */
	abi: Abi;
}

/** A website that knows the address of the user, and may ask for transactions. */
export interface Site {
	origin: string;
	/** The account that it knows. */
	address: string;
	/** Unix time in seconds. */
	since: number;
}

export type SettingsLanguage = 'en' | 'id';

interface Stored {
	/** Raised whenever older values mean something else, see `renew`. */
	version: number;
	theme: 'dark' | 'light' | 'system';
	language: 'id' | 'en' | 'system';
	/** Which character separates decimals. */
	decimal: ',' | '.';
	hideBalance: boolean;
	/** Whether the city of this node may be on the map. Off until asked for. */
	onMap: boolean;
	notifyReceived: boolean;
	notifyIncluded: boolean;
	/** Whether the words of this wallet were shown at least once. */
	wordsSeen: boolean;
	contacts: Contact[];
	contracts: SavedContract[];
	sites: Site[];
}

const KEY = 'kisinode-settings';
const browser = typeof window !== 'undefined';
/** Also used by the script in app.html that sets the theme before the first paint. */
const DEFAULTS: Stored = {
	version: 2,
	theme: 'dark',
	language: 'en',
	decimal: '.',
	hideBalance: false,
	onMap: false,
	notifyReceived: false,
	notifyIncluded: false,
	wordsSeen: false,
	contacts: [],
	contracts: [],
	sites: []
};

/** Until December 2026, every browser stored Indonesian even if nobody had chosen it. So
 * nobody can tell who did, and everybody starts with the new default once. */
function renew(stored: Partial<Stored>): Partial<Stored> {
	if (stored.version === DEFAULTS.version) return stored;
	const { language, decimal } = stored.language === 'system' ? stored : DEFAULTS;
	return { ...stored, version: DEFAULTS.version, language, decimal };
}

function load(): Stored {
	try {
		const stored = JSON.parse(localStorage.getItem(KEY) ?? '{}') as Partial<Stored>;
		return { ...DEFAULTS, ...renew(stored) };
	} catch {
		// Not available or damaged
		return { ...DEFAULTS };
	}
}

class Settings {
	stored = $state(browser ? load() : { ...DEFAULTS });

	constructor() {
		// Another tab or the window for websites, or this tab would undo their changes
		if (browser) {
			addEventListener('storage', ({ key }) => {
				if (key !== KEY) return;
				Object.assign(this.stored, load());
				this.applyTheme();
			});
		}
	}

	get language(): 'id' | 'en' {
		const { language } = this.stored;
		if (language !== 'system') return language;
		return browser && !/^(id|ms|jv|su)\b/.test(navigator.language) ? 'en' : 'id';
	}

	set(change: Partial<Stored>): void {
		Object.assign(this.stored, change);
		try {
			localStorage.setItem(KEY, JSON.stringify(this.stored));
		} catch {
			// Still applies until the tab is closed
		}
		this.applyTheme();
	}

	applyTheme(): void {
		const { theme } = this.stored;
		const light =
			theme === 'light' || (theme === 'system' && matchMedia('(prefers-color-scheme: light)').matches);
		document.documentElement.dataset.theme = light ? 'light' : 'dark';
		document.documentElement.lang = this.language;
	}

	nameOf(address: string): string | undefined {
		const { contacts, contracts } = this.stored;
		return [...contacts, ...contracts].find((known) => known.address === address)?.name;
	}

	/** Brings addresses into the way in which they are written now. */
	async renewAddresses(renew: (address: string) => Promise<string>): Promise<void> {
		const all = async <T extends { address: string }>(list: T[]) =>
			Promise.all(list.map(async (item) => ({ ...item, address: await renew(item.address) })));
		const { contacts, contracts } = this.stored;
		this.set({ contacts: await all(contacts), contracts: await all(contracts) });
	}

	/** Adds a contract, or replaces what is known about it. */
	saveContract(contract: SavedContract): void {
		const others = this.stored.contracts.filter(({ address }) => address !== contract.address);
		this.set({ contracts: [contract, ...others] });
	}
}

export const settings = new Settings();
