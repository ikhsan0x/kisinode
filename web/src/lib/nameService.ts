/** Asks the own node about names, never a server. */
import { decodeEventLog, type Hex } from 'viem';
import { app } from './app.svelte';
import { kisiscan } from './kisiscan.svelte';
import { formatClock, formatDay } from './format';
import { explain, t } from './i18n/index.svelte';
import { NAMES_ABI, callData, fullName, labelIn, labelOf, readData, wordOf } from './names';
import { settings } from './settings.svelte';
import { KISI_NAMES } from './system';

const ZERO_ADDRESS = `0x${'0'.repeat(40)}`;

/** Why names cannot be used yet, in one sentence. */
export function soonText(): string {
	const from = app.status?.servicesFrom;
	return from ? t().names.soon(formatDay(from, app.now), formatClock(from)) : t().names.unavailable;
}

async function ask(functionName: Parameters<typeof callData>[0], args: readonly unknown[]) {
	const answer = await app.call('read', KISI_NAMES, callData(functionName, args));
	if (!answer.success) throw new Error(t().errors.unexpected);
	return readData(functionName, answer.output);
}

export const hexOf = async (address: string): Promise<Hex> =>
	(await app.call('readAddress', address)).hex as Hex;

/** An address of a contract as this site writes it. `null` for zero. */
async function written(hex: unknown): Promise<string | null> {
	const address = String(hex);
	return address === ZERO_ADDRESS ? null : (await app.call('readAddress', address)).address;
}

/** Where a name leads. `null` if nowhere. */
export const resolveName = async (label: string): Promise<string | null> =>
	written(await ask('resolve', [wordOf(label)]));

export interface NameRecord {
	label: string;
	/** `null` if the name is free. */
	owner: string | null;
	/** Unix time in seconds. */
	end: number;
	/** `null` if it leads nowhere, because it is free or has ended. */
	target: string | null;
}

export async function recordOf(label: string): Promise<NameRecord> {
	const [owner, end] = (await ask('record', [wordOf(label)])) as [string, bigint];
	return { label, owner: await written(owner), end: Number(end), target: await resolveName(label) };
}

/** The name that an address has picked, if it still leads there. */
export async function primaryName(address: string): Promise<string | null> {
	const word = (await ask('nameOf', [await hexOf(address)])) as Hex;
	const label = labelIn(word);
	return label ? fullName(label) : null;
}

export interface Receiver {
	address: string;
	hex: string;
	/** Such as `budi.kisi`, if that was typed. */
	name?: string;
}

/** Where a typed name leads. Fails with a text for the user. */
export async function readName(text: string): Promise<Receiver> {
	if (app.status && !app.status.services) throw new Error(soonText());
	const { label, problem } = labelOf(text);
	if (problem) throw new Error(explain(problem));
	const address = await resolveName(label);
	const name = fullName(label);
	if (!address) throw new Error(t().names.nobody(name));
	return { address, hex: await hexOf(address), name };
}

interface Named {
	name?: string;
	address: string;
}

/** Looks every name up again, right before something is signed. Gives what is wrong. */
export async function changedSince(payments: Named[]): Promise<string | null> {
	for (const { name, address } of payments) {
		if (!name) continue;
		if ((await resolveName(labelOf(name).label)) !== address) return t().names.changedNow(name);
	}
	return null;
}

/** Names that lead elsewhere than the last time this wallet paid them. */
export const changedNames = (payments: Named[]) =>
	payments.flatMap(({ name, address }) => {
		const before = name ? settings.stored.paidNames[name] : undefined;
		return before && before !== address ? [{ name: name!, before, address }] : [];
	});

/** Remembers where the names led, once they have been paid. */
export function rememberPaid(payments: Named[]): void {
	const named = payments.filter(({ name }) => name).map(({ name, address }) => [name!, address]);
	if (named.length === 0) return;
	settings.set({ paidNames: { ...settings.stored.paidNames, ...Object.fromEntries(named) } });
}

export interface OwnName extends NameRecord {
	/** Whether others see it for the address that it leads to. */
	primary: boolean;
}

/** Names that a transaction of the history has given to this wallet. */
const given = new Map<string, string[]>();

async function givenBy(id: string, owner: string): Promise<string[]> {
	const known = given.get(id);
	if (known) return known;
	const tx = await app.call('transaction', id);
	const labels = (tx?.logs ?? []).flatMap(({ address, topics, data }) => {
		// Any contract can send events that look the same
		if (address !== KISI_NAMES) return [];
		try {
			const { eventName, args } = decodeEventLog({
				abi: NAMES_ABI,
				topics: topics.map((topic) => `0x${topic}`) as [Hex, ...Hex[]],
				data: `0x${data}`
			});
			const receiver = eventName === 'Registered' ? args.owner : args.to;
			const label = labelIn(args.name);
			return receiver.toLowerCase() === owner && !labelOf(label).problem ? [label] : [];
		} catch {
			return [];
		}
	});
	// A waiting one has no logs yet
	if (tx?.height !== null) given.set(id, labels);
	return labels;
}

/** What KisiScan knows of, which may be wrong. */
async function scanned(): Promise<string[]> {
	const answer = await kisiscan.namesOf(app.address);
	if (!Array.isArray(answer)) return [];
	return answer.flatMap(({ name }) => {
		const { label, problem } = labelOf(String(name));
		return problem ? [] : [label];
	});
}

/** Names that this wallet owns. The contract has no list of them, so they are looked for in
 * the history, in what this device remembers and on KisiScan, and each one is checked with
 * the own node. */
export async function ownNames(): Promise<OwnName[]> {
	const owner = (await hexOf(app.address)).toLowerCase();
	const touching = app.history.filter(
		({ to, steps }) => to === KISI_NAMES || steps.some((step) => step.to === KISI_NAMES)
	);
	const found = await Promise.all(touching.map(({ id }) => givenBy(id, owner)));
	const hints = await scanned();
	const labels = [...new Set([...settings.stored.ownNames, ...found.flat(), ...hints])];
	const records = await Promise.all(labels.map(recordOf));
	const own = records.filter((record) => record.owner === app.address);
	const checked = own.map(async (record) => ({
		...record,
		primary: !!record.target && (await primaryName(record.target)) === fullName(record.label)
	}));
	return (await Promise.all(checked)).sort((a, b) => a.label.localeCompare(b.label));
}
