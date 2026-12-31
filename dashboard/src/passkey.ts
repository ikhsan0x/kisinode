/** Passkeys, so that a finger or a face replaces the login code. The node checks every
 * answer, see `node/src/dashboard/passkey.rs`. */
import type { Action, Assertion } from './types';

const encode = (bytes: ArrayBuffer) =>
	btoa(String.fromCharCode(...new Uint8Array(bytes))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');

function decode(text: string): Uint8Array<ArrayBuffer> {
	const binary = atob(text.replace(/-/g, '+').replace(/_/g, '/'));
	return Uint8Array.from(binary, (char) => char.charCodeAt(0));
}

/** They need a name, not only an address of digits. */
export const supported = () =>
	'PublicKeyCredential' in window && isSecureContext && !/^[\d.]+$|:/.test(location.hostname);

/** What the passkey is used for. The node remembers it with the challenge. */
export type Purpose = { for: 'login' } | { for: 'add'; code: string } | { for: 'action'; action: Action } | { for: 'remove'; id: string };

type Challenge = (purpose: Purpose) => Promise<string>;

/** Asks for the finger. Throws if somebody cancels, or if there is no passkey here. */
export async function prove(challenge: Challenge, purpose: Purpose, ids: string[]): Promise<Assertion> {
	const credential = (await navigator.credentials.get({
		publicKey: {
			challenge: decode(await challenge(purpose)),
			rpId: location.hostname,
			userVerification: 'required',
			allowCredentials: ids.map((id) => ({ type: 'public-key', id: decode(id) }))
		}
	})) as PublicKeyCredential;
	const response = credential.response as AuthenticatorAssertionResponse;
	return {
		id: encode(credential.rawId),
		clientData: encode(response.clientDataJSON),
		authenticatorData: encode(response.authenticatorData),
		signature: encode(response.signature)
	};
}

/** Makes a passkey for this address. */
export async function create(challenge: Challenge, code: string, owner: string, known: string[]) {
	const name = device();
	// Before anything is made, because this is where a wrong code is refused
	const value = decode(await challenge({ for: 'add', code }));
	const credential = (await navigator.credentials.create({
		publicKey: {
			rp: { id: location.hostname, name: 'Kisinode Validator' },
			// The same person every time, so that a new passkey replaces an old one that the
			// node has forgotten. Several servers may all be `localhost`
			user: { id: new TextEncoder().encode(owner), name: owner, displayName: owner },
			challenge: value,
			// The only kind that the node can check
			pubKeyCredParams: [{ type: 'public-key', alg: -7 }],
			authenticatorSelection: { residentKey: 'required', userVerification: 'required' },
			excludeCredentials: known.map((id) => ({ type: 'public-key', id: decode(id) }))
		}
	})) as PublicKeyCredential;
	const response = credential.response as AuthenticatorAttestationResponse;
	const publicKey = response.getPublicKey();
	if (!publicKey) throw new Error('no key');
	return {
		name,
		clientData: encode(response.clientDataJSON),
		authenticatorData: encode(response.getAuthenticatorData()),
		publicKey: encode(publicKey)
	};
}

/** Only so that people recognize it in the list. */
function device(): string {
	const names = ['iPhone', 'iPad', 'Android', 'Macintosh', 'Windows', 'Linux'];
	const name = names.find((name) => navigator.userAgent.includes(name)) ?? 'Browser';
	return name === 'Macintosh' ? 'Mac' : name;
}
