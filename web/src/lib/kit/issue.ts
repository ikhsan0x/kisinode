/** What the forms for new proofs need before anything is sent. */
import type { Hex } from 'viem';
import { readReceiver } from '../contacts';
import { settings } from '../settings.svelte';
import type { Receiver } from '../nameService';
import { linkOf, type Claim } from './proofLink';
import { MOST_AT_ONCE, newSecret } from './proofs';

/** In characters, well within what a link can take. */
export const MOST_TOPIC = 100;
export const MOST_TEXT = 1_000;

export interface Pupil {
	/** As typed. */
	name: string;
	receiver: Receiver;
	text: string;
}

export interface Problem {
	line: number;
	kind: 'nobody' | 'noText' | 'long';
	name: string;
}

/** One person per line: contact or address, then the text of the proof. */
export async function readClass(list: string): Promise<{ pupils: Pupil[]; problems: Problem[]; total: number }> {
	const lines = list.split('\n').flatMap((text, i) => (text.trim() ? [{ line: i + 1, text }] : []));
	const pupils: Pupil[] = [];
	const problems: Problem[] = [];
	for (const { line, text } of lines.slice(0, MOST_AT_ONCE)) {
		const comma = text.indexOf(',');
		const name = (comma < 0 ? text : text.slice(0, comma)).trim();
		const said = comma < 0 ? '' : text.slice(comma + 1).trim().normalize('NFC');
		const receiver = await readReceiver(name).catch(() => undefined);
		if (!receiver) problems.push({ line, kind: 'nobody', name });
		else if (!said) problems.push({ line, kind: 'noText', name });
		else if (said.length > MOST_TEXT) problems.push({ line, kind: 'long', name });
		else pupils.push({ name, receiver, text: said });
	}
	return { pupils, problems, total: lines.length };
}

/** The topic is public forever, so names of the people do not belong there. */
export function looksLikeName(topic: string, names: string[]): boolean {
	const words = ` ${topic.toLowerCase().split(/[^\p{L}\p{N}]+/u).join(' ')} `;
	return names.some((name) => {
		const wanted = name.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean).join(' ');
		return wanted.length >= 3 && words.includes(` ${wanted} `);
	});
}

/** Names under which this person is known here. */
export const namesOf = (receiver: Receiver, typed = ''): string[] =>
	[typed, settings.nameOf(receiver.address) ?? ''].filter((name) => name && !name.startsWith('kisi'));

/** The name of a file only helps to find it, and the link has to stay short. */
const shorter = (name: string) => [...name].slice(0, MOST_TOPIC).join('');

/** A claim with a new secret for each one. */
export const claimFor = (
	issuer: Hex,
	topic: string,
	{ text, print, file }: Pick<Claim, 'text' | 'print' | 'file'>,
	subject?: Receiver
): Claim => ({ issuer, topic, subject: subject?.hex.toLowerCase() as Hex | undefined, secret: newSecret(), text, print, file: file && shorter(file) });

/** The end of a day such as `2027-06-30` on this device, as a Unix time. */
export const endOfDay = (day: string): number => Math.floor(new Date(`${day}T23:59:59`).getTime() / 1000);

/** For a file with every link, the first row with the titles. */
export const linkRows = (titles: string[], claims: Claim[], names: string[], page: string): string[][] => [
	titles,
	...claims.map((claim, i) => [names[i], claim.topic, claim.text ?? claim.file ?? '', linkOf(claim, page)])
];
