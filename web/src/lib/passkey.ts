/**
 * Passkeys as keys of a wallet, through the PRF extension of WebAuthn.
 *
 * A passkey turns a fixed input into 32 secret bytes, and only after its owner
 * has confirmed with a finger, a face or a PIN. The bytes are the same on every
 * device to which iCloud Keychain, Google Password Manager or others copy the
 * passkey. That makes it a backup without a server of ours.
 */

/** Another input would give other wallets, so this must never change. */
const INPUT = new TextEncoder().encode('KISI-v1/passkey');

/** First byte of the user id, which comes back whenever a passkey is used. */
const KINDS = { wallet: 1, lock: 2 } as const;

/** `wallet` holds the words of a wallet. `lock` only opens one that a device
 * already has, since its words are older than the passkey. */
export type PasskeyKind = keyof typeof KINDS;

export interface Passkey {
	id: Uint8Array<ArrayBuffer>;
	/** Missing if the device wants to be asked again for it. */
	secret?: Uint8Array<ArrayBuffer>;
}

/** Newer methods that TypeScript does not know yet. They update the list of
 * passkeys on the device, and nothing depends on them. */
interface Signals {
	signalCurrentUserDetails?(details: {
		rpId: string;
		userId: string;
		name: string;
		displayName: string;
	}): Promise<void>;
	signalUnknownCredential?(details: { rpId: string; credentialId: string }): Promise<void>;
}

const rpId = () => location.hostname;
const signals = () => PublicKeyCredential as unknown as Signals;
const random = (length: number) => crypto.getRandomValues(new Uint8Array(length));

/** Whether it is worth offering. Only using one shows whether it really works. */
export async function passkeysSupported(): Promise<boolean> {
	if (!('PublicKeyCredential' in window)) return false;
	try {
		const capabilities = await PublicKeyCredential.getClientCapabilities?.();
		return capabilities?.['extension:prf'] !== false;
	} catch {
		return true;
	}
}

export async function createPasskey(kind: PasskeyKind): Promise<Passkey & { user: Uint8Array }> {
	const user = random(16);
	user[0] = KINDS[kind];
	const name = `Kisinode ${new Date().toLocaleDateString()}`;
	const credential = await ask(() =>
		navigator.credentials.create({
			publicKey: {
				rp: { id: rpId(), name: 'Kisinode' },
				user: { id: user, name, displayName: name },
				// There is no server that could check an answer
				challenge: random(32),
				pubKeyCredParams: [
					{ type: 'public-key', alg: -7 },
					{ type: 'public-key', alg: -257 }
				],
				authenticatorSelection: { residentKey: 'required', userVerification: 'required' },
				extensions: { prf: { eval: { first: INPUT } } }
			}
		})
	);
	const id = new Uint8Array(credential.rawId);
	const { prf } = credential.getClientExtensionResults();
	const secret = bytes(prf?.results?.first);
	if (!secret && !prf?.enabled) {
		const unknown = { rpId: rpId(), credentialId: base64url(id) };
		signals().signalUnknownCredential?.(unknown).catch(() => {});
		throw new Error('passkey_unsupported');
	}
	return { id, secret, user };
}

/** Asks for the secret of one passkey, or lets the user choose a wallet. */
export async function usePasskey(id?: Uint8Array<ArrayBuffer>): Promise<Required<Passkey>> {
	const credential = await ask(() =>
		navigator.credentials.get({
			publicKey: {
				rpId: rpId(),
				challenge: random(32),
				allowCredentials: id ? [{ type: 'public-key', id }] : [],
				userVerification: 'required',
				extensions: { prf: { eval: { first: INPUT } } }
			}
		})
	);
	const user = bytes((credential.response as AuthenticatorAssertionResponse).userHandle);
	if (!id && user?.[0] === KINDS.lock) throw new Error('passkey_only_lock');
	const secret = bytes(credential.getClientExtensionResults().prf?.results?.first);
	if (!secret) throw new Error('passkey_unsupported');
	return { id: new Uint8Array(credential.rawId), secret };
}

/** Shows the address in the list of passkeys, to tell several wallets apart. */
export function namePasskey(user: Uint8Array, name: string): void {
	const details = { rpId: rpId(), userId: base64url(user), name, displayName: name };
	signals().signalCurrentUserDetails?.(details).catch(() => {});
}

async function ask(action: () => Promise<Credential | null>): Promise<PublicKeyCredential> {
	try {
		const credential = await action();
		if (credential) return credential as PublicKeyCredential;
	} catch (error) {
		// Browsers do not tell apart whether the user or something else said no
		console.warn(error);
	}
	throw new Error('passkey_canceled');
}

function bytes(source: BufferSource | null | undefined): Uint8Array<ArrayBuffer> | undefined {
	if (!source) return undefined;
	const view = ArrayBuffer.isView(source)
		? new Uint8Array(source.buffer, source.byteOffset, source.byteLength)
		: new Uint8Array(source);
	return Uint8Array.from(view);
}

function base64url(bytes: Uint8Array): string {
	const text = btoa(String.fromCharCode(...bytes));
	return text.replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '');
}
