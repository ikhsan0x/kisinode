/** Proofs about the user and by the user. Events of a server only say where to look: every
 * proof is confirmed by the chain. */
import type { Hex } from 'viem';
import { app } from '../app.svelte';
import { settings, type IssuedProof } from '../settings.svelte';
import { ABIS, events, type Seen } from './contracts';
import { issuedHere } from './issued';
import { isKnown, readPerson, whoIs, type Who } from './people';
import { NOBODY, stateOf, topicOf, type ProofKey, type Verdict } from './proofs';

export interface Listed extends ProofKey {
	/** What the topic says, if somebody has told it. */
	title?: string;
	/** The subject, written as people see it. */
	to?: string;
	verdict: Verdict;
	/** With the secret, if this device has issued it. */
	kept?: IssuedProof;
}

export interface AboutYou extends Listed {
	who: Who;
}

/** Strangers can write as much as they like about anybody. */
const MOST_FROM_CONTACTS = 100;
const MOST_FROM_OTHERS = 50;
const AGE_SECONDS = 30;

type Issued = { issuer: Hex; topic: Hex; subject: Hex; content: Hex };
const issuedEvents = async (filter: Partial<Issued>) =>
	(await events<Issued>(app.kit!.proofs, ABIS.KisiProofs, 'Issued', filter, AGE_SECONDS)).reverse();

const keyOf = ({ args }: Seen<Issued>): ProofKey => ({
	issuer: args.issuer.toLowerCase() as Hex,
	topic: args.topic,
	subject: args.subject === NOBODY ? undefined : (args.subject.toLowerCase() as Hex),
	content: args.content
});

const keyOfKept = ({ claim, content }: IssuedProof): ProofKey => ({
	issuer: claim.issuer,
	topic: topicOf(claim.topic),
	subject: claim.subject,
	content
});

/** A proof that was renewed has several events. */
const once = (keys: ProofKey[]): ProofKey[] => [
	...new Map(keys.map((key) => [`${key.issuer}${key.topic}${key.subject}${key.content}`, key])).values()
];

/** Anybody can describe a topic, but only with the text that has this hash. */
async function titlesOf(topics: Hex[]): Promise<Map<Hex, string>> {
	if (!topics.length) return new Map();
	const filter = { topic: [...new Set(topics)] };
	type Described = { topic: Hex; text: string };
	const described = await events<Described>(app.kit!.proofs, ABIS.KisiProofs, 'TopicDescribed', filter, AGE_SECONDS).catch(
		() => []
	);
	return new Map(described.flatMap(({ args }) => (topicOf(args.text) === args.topic ? [[args.topic, args.text]] : [])));
}

async function confirm(keys: ProofKey[]): Promise<Listed[]> {
	const titles = await titlesOf(keys.map(({ topic }) => topic));
	return Promise.all(
		keys.map(async (key) => ({
			...key,
			title: titles.get(key.topic),
			to: key.subject && (await readPerson(key.subject)).address,
			verdict: await stateOf(key)
		}))
	);
}

export async function aboutYou(): Promise<AboutYou[]> {
	const { hex } = await readPerson(app.address);
	const all = once((await issuedEvents({ subject: hex })).map(keyOf));
	const contacts = await Promise.all(settings.stored.contacts.map(({ address }) => readPerson(address)));
	const isContact = ({ issuer }: ProofKey) => contacts.some((contact) => contact.hex.toLowerCase() === issuer);
	const chosen = [
		...all.filter(isContact).slice(0, MOST_FROM_CONTACTS),
		...all.filter((key) => !isContact(key)).slice(0, MOST_FROM_OTHERS)
	];
	const people = new Map<Hex, Promise<Who>>();
	const withWho = (await confirm(chosen))
		// What a server has made up
		.filter(({ verdict }) => verdict.state !== 'unknown')
		.map(async (listed) => {
			if (!people.has(listed.issuer)) people.set(listed.issuer, whoIs(listed.issuer));
			return { ...listed, who: await people.get(listed.issuer)! };
		});
	return Promise.all(withWho);
}

export const fromStrangers = (all: AboutYou[]) => all.filter(({ who }) => !isKnown(who));

/** The newest first: what this device has kept, and what was issued elsewhere. `hints` is
 * false if the server could not be asked about the latter. */
export async function byYou(most: number): Promise<{ list: Listed[]; total: number; hints: boolean }> {
	const { hex } = await readPerson(app.address);
	const issuer = hex.toLowerCase() as Hex;
	const kept = issuedHere(issuer).reverse();
	let hints = true;
	const seen = await issuedEvents({ issuer: hex }).catch(() => {
		hints = false;
		return [];
	});
	const elsewhere = once(seen.map(keyOf)).filter((key) => !kept.some(({ content }) => content === key.content));
	const keys = [...kept.map(keyOfKept), ...elsewhere];
	const list = (await confirm(keys.slice(0, most))).map((listed) => {
		const own = kept.find(({ content }) => content === listed.content);
		return { ...listed, title: own?.claim.topic ?? listed.title, kept: own };
	});
	return { list, total: keys.length, hints };
}

/** One proof of the user, or about the user. */
export async function oneProof(content: Hex): Promise<Listed | undefined> {
	const { hex } = await readPerson(app.address);
	const kept = issuedHere(hex.toLowerCase() as Hex).find((proof) => proof.content === content);
	const key = kept
		? keyOfKept(kept)
		: [...(await issuedEvents({ issuer: hex })), ...(await issuedEvents({ subject: hex }))]
				.map(keyOf)
				.find((found) => found.content === content);
	if (!key) return undefined;
	const [listed] = await confirm([key]);
	return { ...listed, title: kept?.claim.topic ?? listed.title, kept };
}
