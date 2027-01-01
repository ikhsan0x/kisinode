/** Who an address is, also on the public page, which has no wallet and no node. Names
 * that a proof itself contains never count: only contacts of this device, and .kisi names
 * that their owner has picked. */
import { decodeFunctionResult, type Hex } from 'viem';
import { app } from '../app.svelte';
import { parsePaymentLink } from '../format';
import { NAMES_ABI, callData, fullName, isName, labelIn, labelOf, wordOf } from '../names';
import { settings } from '../settings.svelte';
import { KISI_NAMES } from '../system';
import { ask } from './proofs';

export interface Account {
	address: string;
	hex: Hex;
}

/** An address in any format. Fails if it is none. */
async function readAddress(text: string): Promise<Account> {
	if (app.status) {
		const { address, hex } = await app.call('readAddress', text);
		return { address, hex: hex as Hex };
	}
	// Without a node, the same code runs on this page
	const wasm = await import('../wasm/kisi');
	await wasm.default();
	const [address, hex] = wasm.readAddress(text);
	return { address, hex: hex as Hex };
}

async function askNames(functionName: 'nameOf' | 'resolve', arg: Hex): Promise<Hex> {
	const { hex } = await readAddress(KISI_NAMES);
	const data = await ask(hex, callData(functionName, [arg]));
	return decodeFunctionResult({ abi: NAMES_ABI, functionName, data }) as Hex;
}

/** The name that an address has picked, if it leads back to it. */
async function nameBackTo(hex: Hex): Promise<string | undefined> {
	const label = labelIn(await askNames('nameOf', hex));
	if (!label || labelOf(label).problem) return undefined;
	const target = await askNames('resolve', wordOf(label));
	return target.toLowerCase() === hex.toLowerCase() ? fullName(label) : undefined;
}

/** A contact, a name such as `budi.kisi`, or an address. Fails if it is nobody. */
export async function readPerson(text: string): Promise<Account> {
	const wanted = text.trim().toLowerCase();
	const contact = settings.stored.contacts.find(({ name }) => name.toLowerCase() === wanted);
	const typed = contact?.address ?? parsePaymentLink(text).address;
	if (!isName(typed)) return readAddress(typed);
	const target = await askNames('resolve', wordOf(labelOf(typed).label));
	if (BigInt(target) === 0n) throw new Error('nobody');
	return readAddress(target);
}

export interface Who {
	address: string;
	isUser: boolean;
	/** What this device calls it. */
	contact?: string;
	kisiName?: string;
}

/** Whether there is a reason to believe that this is who the user thinks it is. */
export const isKnown = ({ isUser, contact, kisiName }: Who): boolean => isUser || !!contact || !!kisiName;

export async function whoIs(hex: Hex): Promise<Who> {
	const { address } = await readAddress(hex);
	const contact = settings.stored.contacts.find((known) => known.address === address)?.name;
	// A name that cannot be looked up only makes somebody a stranger
	const kisiName = await nameBackTo(hex).catch(() => undefined);
	return { address, isUser: address === app.address, contact, kisiName };
}
