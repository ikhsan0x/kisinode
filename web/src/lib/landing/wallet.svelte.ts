import { resolve } from '$app/paths';
import { settings } from '#lib/settings.svelte.ts';
import { WIDE } from '#lib/view.ts';

/** The website of the wallet that fits to this screen. Before the page runs, the one that
 * works everywhere. */
class Wallet {
	href = $state<string>(resolve('/app'));

	choose(): void {
		if (matchMedia(WIDE).matches && settings.stored.view !== 'mobile') this.href = resolve('/desktop');
	}
}

export const wallet = new Wallet();
