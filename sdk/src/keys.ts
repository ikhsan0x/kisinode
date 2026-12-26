import init, { SessionKeys, addressOf } from '../build/kisi_sdk.js';
import wasm from '../build/wasm.js';

let loading: Promise<unknown> | undefined;

/** Has to be called before the first key. A website needs 'wasm-unsafe-eval' in the
 * `script-src` of its content security policy, if it has one. */
export function ready(): Promise<unknown> {
	const bytes = () => Uint8Array.from(atob(wasm), (letter) => letter.charCodeAt(0));
	return (loading ??= init({ module_or_path: bytes() }));
}

export { SessionKeys, addressOf };
