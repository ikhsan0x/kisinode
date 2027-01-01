/** The link to a proof, see "Links" in kips/kip-18.md. Everything after `#` stays in the
 * browser and never reaches a server. It comes from strangers, so reading it never fails
 * with an exception, and everything in it has a limit. */
import { bytesToHex, concat, hexToBytes, keccak256, type Hex } from 'viem';

/** Everything that somebody needs to check a proof. It has `text` or `print`. */
export interface Claim {
	issuer: Hex;
	/** Such as `Ijazah SMA 2027`. */
	topic: string;
	/** Whom it is about. */
	subject?: Hex;
	/** 16 bytes. */
	secret: Hex;
	/** What was confirmed, as text. */
	text?: string;
	/** SHA-256 of the document, if it was a file. */
	print?: Hex;
	/** Name of that file, as a hint. */
	file?: string;
}

const VERSION = '1';
const HAS_SUBJECT = 1;
const IS_DOCUMENT = 2;
/** In bytes of UTF-8. The forms of the wallet allow less. */
const MOST_BYTES = { topic: 400, text: 4_000, file: 400 };
/** Longer than any link within these limits. */
const LONGEST_LINK = 7_000;
const CHECKSUM = 4;

const utf8 = new TextEncoder();

function textPart(text: string, most: number): Uint8Array[] {
	const bytes = utf8.encode(text);
	if (bytes.length > most) throw new RangeError('too long');
	return [Uint8Array.of(bytes.length >> 8, bytes.length & 255), bytes];
}

const checksum = (bytes: Uint8Array) => keccak256(bytes, 'bytes').slice(0, CHECKSUM);

export function linkOf({ issuer, topic, subject, secret, text, print, file = '' }: Claim, page: string): string {
	const document = print !== undefined;
	const flags = (subject ? HAS_SUBJECT : 0) | (document ? IS_DOCUMENT : 0);
	const body = concat([
		Uint8Array.of(flags),
		hexToBytes(issuer),
		hexToBytes(secret),
		...(subject ? [hexToBytes(subject)] : []),
		...textPart(topic, MOST_BYTES.topic),
		...(document ? [hexToBytes(print), ...textPart(file, MOST_BYTES.file)] : textPart(text ?? '', MOST_BYTES.text))
	]);
	const base64 = btoa(String.fromCharCode(...concat([body, checksum(body)])));
	return `${page}#${VERSION}${base64.replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', '')}`;
}

/** `null` if the link is damaged or not one of these. */
export function readLink(hash: string): Claim | null {
	const link = hash.replace(/^#/, '');
	if (link.length > LONGEST_LINK || !link.startsWith(VERSION) || !/^[A-Za-z0-9_-]*$/.test(link)) return null;
	try {
		const base64 = link.slice(VERSION.length).replaceAll('-', '+').replaceAll('_', '/');
		const all = Uint8Array.from(atob(base64), (char) => char.charCodeAt(0));
		const body = all.subarray(0, -CHECKSUM);
		if (bytesToHex(checksum(body)) !== bytesToHex(all.subarray(-CHECKSUM))) return null;
		return readBody(body);
	} catch {
		return null;
	}
}

/** Throws if something is missing or too long. */
function readBody(body: Uint8Array): Claim | null {
	let at = 0;
	const take = (length: number) => {
		if (at + length > body.length) throw new RangeError('cut off');
		return body.subarray(at, (at += length));
	};
	const hex = (length: number) => bytesToHex(take(length));
	const text = (most: number) => {
		const [high, low] = take(2);
		const length = high * 256 + low;
		if (length > most) throw new RangeError('too long');
		return new TextDecoder('utf-8', { fatal: true }).decode(take(length));
	};

	const [flags] = take(1);
	if (flags & ~(HAS_SUBJECT | IS_DOCUMENT)) return null;
	const claim: Claim = { issuer: hex(20), secret: hex(16), topic: '' };
	if (flags & HAS_SUBJECT) claim.subject = hex(20);
	claim.topic = text(MOST_BYTES.topic);
	if (flags & IS_DOCUMENT) {
		claim.print = hex(32);
		const file = text(MOST_BYTES.file);
		if (file) claim.file = file;
	} else {
		claim.text = text(MOST_BYTES.text);
	}
	return at === body.length && claim.topic.trim() ? claim : null;
}

const BASE58 = '123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz';
/** Enough for 16 bytes. */
const SECRET_LENGTH = 22;

/** The secret as people type it. */
export function writeSecret(secret: Hex): string {
	let number = BigInt(secret);
	let text = '';
	for (let i = 0; i < SECRET_LENGTH; i++, number /= 58n) text = BASE58[Number(number % 58n)] + text;
	return text;
}

/** `null` if it is not a secret code. */
export function readSecret(text: string): Hex | null {
	const digits = text.replace(/\s/g, '');
	if (digits.length !== SECRET_LENGTH) return null;
	let number = 0n;
	for (const digit of digits) {
		const value = BASE58.indexOf(digit);
		if (value < 0) return null;
		number = number * 58n + BigInt(value);
	}
	return number < 2n ** 128n ? `0x${number.toString(16).padStart(32, '0')}` : null;
}
