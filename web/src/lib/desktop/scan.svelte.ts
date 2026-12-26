/** An answer of KisiScan: missing until it arrives, and `null` if there is none. Asks again
 * after `every` milliseconds, and whenever the question changes. Call it while a component is
 * created. */
export function scanned<T>(
	ask: () => Promise<T | null>,
	every?: number
): { readonly value: T | null | undefined } {
	let value = $state.raw<T | null>();
	$effect(() => {
		let outdated = false;
		const load = async (again: boolean) => {
			const answer = await ask();
			// Old numbers are better than none
			if (!outdated && (answer !== null || !again)) value = answer;
		};
		void load(false);
		const timer = every === undefined ? undefined : setInterval(load, every, true);
		return () => {
			outdated = true;
			clearInterval(timer);
		};
	});
	return {
		get value() {
			return value;
		}
	};
}
