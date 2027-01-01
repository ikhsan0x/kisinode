/** Stands in for the node of the wallet in unit tests. Addresses are `kisi` and the 40 hex
 * digits, which is enough to follow where they go. */
import { app } from '../src/lib/app.svelte';
import { settings } from '../src/lib/settings.svelte';

export const hexAddress = (digit: string) => `0x${digit.repeat(40)}` as const;
export const address = (digit: string) => `kisi${digit.repeat(40)}`;

type Methods = Record<string, (...args: any[]) => unknown>;

/** Replaces the worker, and gives the wallet of `1`. Every other method fails. */
export function fakeNode(methods: Methods = {}): void {
	const all: Methods = {
		readAddress: (text: string) => {
			const digits = /^(?:0x|kisi)([0-9a-f]{40})$/i.exec(text)?.[1].toLowerCase();
			if (!digits) throw new Error('bad_address');
			return { address: `kisi${digits}`, hex: `0x${digits}` };
		},
		...methods
	};
	app.address = address('1');
	app.call = (async (method: string, ...args: unknown[]) => {
		if (!all[method]) throw new Error(`unexpected call of ${method}`);
		return all[method](...args);
	}) as typeof app.call;
}

/** Nothing may stay from one test for the next one. */
const DEFAULTS = structuredClone(settings.stored);
export const freshSettings = (change: Partial<typeof DEFAULTS> = {}) =>
	Object.assign(settings.stored, structuredClone(DEFAULTS), change);

// There is no page to paint
settings.applyTheme = () => {};
