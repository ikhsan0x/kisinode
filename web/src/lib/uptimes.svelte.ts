import { kisiscan, type Uptime } from './kisiscan.svelte';

/** KisiScan does not count more often than this. */
const EVERY_MS = 60_000;

/** How reliable the validators are, by address. Missing as long as KisiScan has not
 * answered, and on networks without one. */
export function uptimes(): { readonly value: Map<string, Uptime> | undefined } {
	let value = $state.raw<Map<string, Uptime>>();
	$effect(() => {
		let over = false;
		const ask = async () => {
			const answer = await kisiscan.uptimes();
			if (answer && !over) value = answer;
		};
		void ask();
		const timer = setInterval(ask, EVERY_MS);
		return () => {
			over = true;
			clearInterval(timer);
		};
	});
	return {
		get value() {
			return value;
		}
	};
}
