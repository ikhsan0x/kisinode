import { app } from './app.svelte';

/** Refreshes this often even without new blocks, since numbers such as the
 * transactions per second fall over time. */
const BEAT_SECONDS = 5;

/** The answer to a question about the chain. Asks again with every new block. */
export function latest<T>(ask: () => Promise<T>): { readonly value: T | undefined } {
	let value = $state.raw<T>();
	// Both change rarely, while `app.status` itself changes several times per second
	const height = $derived(app.status?.height);
	const beat = $derived(Math.floor(app.now / BEAT_SECONDS));
	$effect(() => {
		void beat;
		if (height === undefined) return;
		let outdated = false;
		ask().then(
			(answer) => {
				if (!outdated) value = answer;
			},
			// The node has stopped, which the layout shows
			() => {}
		);
		return () => (outdated = true);
	});
	return {
		get value() {
			return value;
		}
	};
}
