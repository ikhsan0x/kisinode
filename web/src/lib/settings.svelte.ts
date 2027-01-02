/** Preferences of the user. They stay in this browser. */
import type { Abi } from 'viem';
import type { Claim } from './kit/proofLink';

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

/** `black` is called Dark in the settings. `dim` was the only one until December 2026. */
export type Night = 'dim' | 'black';

interface Stored {
	/** Raised whenever older values mean something else, see `renew`. */
	version: number;
	theme: 'dark' | 'light' | 'system';
	/** What dark looks like. */
	night: Night;
	language: 'id' | 'en' | 'system';
	/** Which character separates decimals. */
	decimal: ',' | '.';
	hideBalance: boolean;
	/** Whether the city of this node may be on the map. Off until asked for. */
	onMap: boolean;
	/** Whether the node connects with other browsers, and not only with servers. */
	direct: boolean;
	notifyReceived: boolean;
	notifyIncluded: boolean;
	/** Whether the words of this wallet were shown at least once. */
	wordsSeen: boolean;
	contacts: Contact[];
	contracts: SavedContract[];
	sites: Site[];
	/** Which website the user prefers on a computer. Missing before they have chosen. */
	view?: 'mobile' | 'desktop';
	/** Where each name led when this wallet paid it last, to notice a change. */
	paidNames: Record<string, string>;
	/** Names that this wallet has registered or looked up as its own. */
	ownNames: string[];
	/** Registrations that have only done the first of their two steps. */
	registrations: Registration[];
	/** Shared wallets that this device knows, and how the user calls them. */
	shared: { address: string; name: string }[];
	/** Proofs that this device has issued. Only the links have their secrets, so they are
	 * lost together with this. */
	proofs: IssuedProof[];
	/** Private transactions of the last days, the newest first. */
	hidden: HiddenTransaction[];
}

/** See `hidden.ts`. */
export interface HiddenTransaction {
	id: string;
	sender: string;
	/** Unix time in seconds at which everybody drops it. */
	until: number;
}

/** See `kit/proofs.ts`. */
export interface IssuedProof {
	network: string;
	/** What `linkOf` takes. */
	claim: Claim;
	/** What the chain has. */
	content: `0x${string}`;
	/** Unix times in seconds. `expires` is 0 for no end. */
	issued: number;
	expires: number;
}

/** What a registration needs after the page was closed, see `registration.svelte.ts`. */
export interface Registration {
	network: string;
	owner: string;
	label: string;
	years: number;
	secret: `0x${string}`;
	/** Unix time in seconds, from before the first step was sent. */
	since: number;
	/** Id of the first transaction, and of the second one. */
	commit?: string;
	register?: string;
}

const KEY = 'kisinode-settings';
const browser = typeof window !== 'undefined';
/** Also used by the script in app.html that sets the theme before the first paint. */
const DEFAULTS: Stored = {
	version: 2,
	theme: 'dark',
	night: 'dim',
	language: 'en',
	decimal: '.',
	hideBalance: false,
	onMap: false,
	direct: true,
	notifyReceived: false,
	notifyIncluded: false,
	wordsSeen: false,
	contacts: [],
	contracts: [],
	sites: [],
	paidNames: {},
	ownNames: [],
	registrations: [],
	shared: [],
	proofs: [],
	hidden: []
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

	/** `false` if the change could not be saved, and only lasts until the tab is closed. */
	set(change: Partial<Stored>): boolean {
		Object.assign(this.stored, change);
		let saved = true;
		try {
			localStorage.setItem(KEY, JSON.stringify(this.stored));
		} catch {
			saved = false;
		}
		this.applyTheme();
		return saved;
	}

	/** Forgets everything that belongs to the wallet. How the site looks stays. */
	forgetWallet(): void {
		const { contacts, contracts, sites, paidNames, ownNames, registrations, shared, proofs, hidden } = DEFAULTS;
		const { wordsSeen, onMap } = DEFAULTS;
		this.set(
			structuredClone({
				contacts, contracts, sites, paidNames, ownNames, registrations, shared, proofs, hidden, wordsSeen, onMap
			})
		);
	}

	/** Changes the theme. What dark looks like is kept for later. */
	setLook(look: Night | 'light' | 'system'): void {
		const isDark = look === 'dim' || look === 'black';
		this.set(isDark ? { theme: 'dark', night: look } : { theme: look });
	}

	applyTheme(): void {
		const { theme, night } = this.stored;
		const light =
			theme === 'light' || (theme === 'system' && matchMedia('(prefers-color-scheme: light)').matches);
		document.documentElement.dataset.theme = light ? 'light' : night;
		const ground = getComputedStyle(document.documentElement).getPropertyValue('--ground');
		document.querySelector('meta[name=theme-color]')?.setAttribute('content', ground);
		document.documentElement.lang = this.language;
	}

	nameOf(address: string): string | undefined {
		const { contacts, shared, contracts } = this.stored;
		return [...contacts, ...shared, ...contracts].find((known) => known.address === address)?.name;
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

	/** Forgets a contract. The chain keeps it. */
	removeContract(address: string): void {
		this.set({ contracts: this.stored.contracts.filter((contract) => contract.address !== address) });
	}

	/** From then on, the website has to ask for the address again. */
	removeSite(origin: string): void {
		this.set({ sites: this.stored.sites.filter((site) => site.origin !== origin) });
	}
}

export const settings = new Settings();
