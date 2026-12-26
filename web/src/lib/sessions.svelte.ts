import { app } from './app.svelte';
import { t } from './i18n/index.svelte';
import type { SessionView } from './node/types';

/** How many transactions the keys of one session can sign. */
export const KEYS = 256;
/** In seconds. The network does not allow more than 7 days, so there is some room left. */
export const LENGTHS = { hour: 3_600, day: 86_400, week: 7 * 86_400 - 600 };

/** Sessions of this wallet, also those of other devices. Call it while a component is
 * created. */
export function openSessions() {
	let open = $state.raw<SessionView[]>();
	const height = $derived(app.status?.height);

	$effect(() => {
		void height;
		void app.history;
		refresh();
	});

	function refresh() {
		app.call('sessions').then((sessions) => (open = sessions), () => (open = []));
	}

	return {
		/** Missing until the node has answered. */
		get list() {
			return open;
		},
		refresh
	};
}

/** Who uses a session. */
export const sessionName = ({ name, here }: SessionView): string =>
	name ?? (here ? t().sessions.own : t().sessions.elsewhere);
