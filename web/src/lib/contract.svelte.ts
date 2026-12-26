import { abiFor, functionsOf, isRead, TOKEN } from './abi';
import { app } from './app.svelte';
import { kisiscan } from './kisiscan.svelte';
import { latest } from './latest.svelte';
import { settings } from './settings.svelte';

/** Everything that this device can tell about a contract. Call it while a component is
 * created. */
export function contractAt(address: () => string) {
	/** `null` if this is no address. */
	const account = latest(() => app.call('account', address()).catch(() => null), { timed: false });
	$effect(() => void kisiscan.ask(address()));

	const isSaved = $derived(settings.stored.contracts.some((contract) => contract.address === address()));
	/** What the user told, the verified source code, or how all tokens work. */
	const abi = $derived(abiFor(address()) ?? (account.value?.token ? TOKEN.abi : undefined));
	const functions = $derived(functionsOf(abi ?? []));
	/** Its creator sees it before the block is there. */
	const isArriving = $derived(app.history.some(({ height }) => height === null));

	return {
		get account() {
			return account.value;
		},
		get abi() {
			return abi;
		},
		get name() {
			return settings.nameOf(address()) ?? account.value?.token?.name;
		},
		get isSaved() {
			return isSaved;
		},
		get isVerified() {
			return kisiscan.abiOf(address()) !== undefined;
		},
		get isArriving() {
			return isArriving;
		},
		/** Functions that cost nothing. */
		get reads() {
			return functions.filter(isRead);
		},
		get writes() {
			return functions.filter((item) => !isRead(item));
		}
	};
}

/** A function that KisiScan or another website has filled in already, as `f` and `v`. */
export function readFilled(params: Pick<URLSearchParams, 'get'>): { selector: string | null; values: string[] } {
	const selector = params.get('f');
	try {
		const values: unknown = JSON.parse(params.get('v') ?? '[]');
		return { selector, values: Array.isArray(values) ? values.map(String) : [] };
	} catch {
		return { selector, values: [] };
	}
}
