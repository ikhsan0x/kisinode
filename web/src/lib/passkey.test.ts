import { afterEach, beforeEach, expect, spyOn, test } from 'bun:test';
import { createPasskey, usePasskey } from './passkey';

/** What the browser was asked for. */
let asked: any;
let answer: () => unknown;
const before = { navigator: globalThis.navigator, location: globalThis.location };

const credential = (user: number, secret?: Uint8Array, prf: object = {}) => ({
	rawId: new Uint8Array([9, 9]).buffer,
	response: { userHandle: new Uint8Array([user, 5]).buffer },
	getClientExtensionResults: () => ({ prf: { ...prf, results: secret && { first: secret.buffer } } })
});

beforeEach(() => {
	const respond = async ({ publicKey }: any) => {
		asked = publicKey;
		return answer();
	};
	const define = (name: string, value: unknown) =>
		Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
	define('navigator', { credentials: { create: respond, get: respond } });
	define('location', { hostname: 'kisinode.test' });
	define('PublicKeyCredential', {});
	spyOn(console, 'warn').mockImplementation(() => {});
});

afterEach(() => {
	for (const [name, value] of Object.entries(before)) {
		Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
	}
	delete (globalThis as any).PublicKeyCredential;
});

const SECRET = new Uint8Array(32).fill(7);

/** Wallets are made from it. If this test fails, people cannot open theirs anymore. */
test('the input never changes', async () => {
	answer = () => credential(1, SECRET);
	await usePasskey();
	expect(new TextDecoder().decode(asked.extensions.prf.eval.first)).toBe('KISI-v1/passkey');
	expect(asked.rpId).toBe('kisinode.test');
	await createPasskey('wallet');
	expect(new TextDecoder().decode(asked.extensions.prf.eval.first)).toBe('KISI-v1/passkey');
});

test('a person is always asked to confirm', async () => {
	answer = () => credential(1, SECRET);
	expect((await usePasskey(new Uint8Array([1]))).secret).toEqual(SECRET);
	expect(asked.userVerification).toBe('required');
	expect(asked.allowCredentials).toHaveLength(1);
	await createPasskey('lock');
	expect(asked.authenticatorSelection).toEqual({ residentKey: 'required', userVerification: 'required' });
});

test('a passkey that only opens a wallet is not taken for one', async () => {
	answer = () => credential(2, SECRET);
	expect(usePasskey()).rejects.toThrow('passkey_only_lock');
	// But it opens the one that it belongs to
	expect((await usePasskey(new Uint8Array([1]))).secret).toEqual(SECRET);
});

test('the kind is in the passkey itself', async () => {
	answer = () => credential(1, SECRET);
	expect((await createPasskey('wallet')).user[0]).toBe(1);
	expect((await createPasskey('lock')).user[0]).toBe(2);
});

test('nothing goes on without a secret', async () => {
	answer = () => credential(1);
	expect(usePasskey()).rejects.toThrow('passkey_unsupported');
	expect(createPasskey('wallet')).rejects.toThrow('passkey_unsupported');
	// Some devices only give it when they are asked again
	answer = () => credential(1, undefined, { enabled: true });
	expect((await createPasskey('wallet')).secret).toBeUndefined();
	answer = () => null;
	expect(usePasskey()).rejects.toThrow('passkey_canceled');
	answer = () => {
		throw new Error('NotAllowedError');
	};
	expect(usePasskey()).rejects.toThrow('passkey_canceled');
});
