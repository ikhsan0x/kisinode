/** Preferences of the user. They stay in this browser. */

export interface Contact {
	name: string;
	address: string;
}

interface Stored {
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
}

const KEY = 'kisinode-settings';
const browser = typeof window !== 'undefined';
/** Also used by the script in app.html that sets the theme before the first paint. */
const DEFAULTS: Stored = {
	theme: 'dark',
	language: 'id',
	decimal: ',',
	hideBalance: false,
	onMap: false,
	notifyReceived: false,
	notifyIncluded: false,
	wordsSeen: false,
	contacts: []
};

function load(): Stored {
	try {
		const stored = JSON.parse(localStorage.getItem(KEY) ?? '{}') as Partial<Stored>;
		return { ...DEFAULTS, ...stored };
	} catch {
		// Not available or damaged
		return { ...DEFAULTS };
	}
}

class Settings {
	stored = $state(browser ? load() : { ...DEFAULTS });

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
		return this.stored.contacts.find((contact) => contact.address === address)?.name;
	}
}

export const settings = new Settings();
