/** Translates between what people type and what contracts understand. */
import {
	decodeErrorResult,
	decodeEventLog,
	decodeFunctionData,
	decodeFunctionResult,
	encodeDeployData,
	encodeFunctionData,
	parseAbi,
	toFunctionSelector,
	type Abi,
	type AbiFunction,
	type AbiParameter,
	type Hex
} from 'viem';
import { formatAbiParams } from 'viem/utils';
import names from '../../../contracts/build/KisiNames.json';
import scheduler from '../../../contracts/build/KisiScheduler.json';
import vrf from '../../../contracts/build/KisiVrf.json';
import multiSend from '../../../contracts/build/MultiSend.json';
import token from '../../../contracts/build/Token.json';
import { isItem } from './abiItem';
import { app } from './app.svelte';
import { t } from './i18n/index.svelte';
import type { Answer, LogView, TransactionView } from './node/types';
import { kisiscan } from './kisiscan.svelte';
import { settings } from './settings.svelte';
import { KISI_NAMES, KISI_SCHEDULER, KISI_VRF, MULTI_SEND } from './system';

export type { Abi, AbiFunction, AbiParameter, Hex };

/** The token that this site can create, made from `contracts/src/Token.sol`. */
export const TOKEN = { abi: token.abi as Abi, bytecode: token.bytecode as Hex };

export interface Compiled {
	/** Missing if the user only has the code. */
	abi?: Abi;
	bytecode: Hex;
}

const isHex = (text: string) => /^(0x)?([0-9a-f]{2})+$/i.test(text);
const withPrefix = (text: string) => (text.startsWith('0x') ? text : `0x${text}`) as Hex;

function parseJson(text: string): any {
	try {
		return JSON.parse(text);
	} catch {
		return undefined;
	}
}

/** Reads the files of Foundry, Hardhat and solc, or plain bytecode. */
export function readCompiled(text: string): Compiled | null {
	const plain = text.trim();
	if (isHex(plain)) return { bytecode: withPrefix(plain) };
	const json = parseJson(plain);
	const code = [json?.bytecode, json?.bytecode?.object, json?.evm?.bytecode?.object].find(
		(code) => typeof code === 'string'
	);
	if (!code || !isHex(code)) return null;
	const abi = Array.isArray(json.abi) ? (json.abi as Abi) : undefined;
	return { abi, bytecode: withPrefix(code) };
}

/** Reads a list in JSON, a file of a compiler, or lines such as
 * `function name() view returns (string)`. */
export function readAbi(text: string): Abi | null {
	const json = parseJson(text);
	const list = Array.isArray(json) ? json : json?.abi;
	if (Array.isArray(list)) return list.every(isItem) ? (list as Abi) : null;
	const lines = text.split(/[\n;]/).map((line) => line.trim());
	try {
		const abi = parseAbi(lines.filter(Boolean)) as Abi;
		return abi.length > 0 ? abi : null;
	} catch {
		return null;
	}
}

export function functionsOf(abi: Abi): AbiFunction[] {
	return abi.filter((item): item is AbiFunction => item.type === 'function');
}

export const isRead = ({ stateMutability }: AbiFunction) =>
	stateMutability === 'view' || stateMutability === 'pure';

export function constructorOf(abi: Abi | undefined) {
	return abi?.find((item) => item.type === 'constructor');
}

/** Such as `transfer(address to, uint256 amount)`. */
export const signatureOf = ({ name, inputs }: AbiFunction) =>
	`${name}(${formatAbiParams(inputs, { includeName: true })})`;

/** A value that does not fit to the type of its parameter. */
export class BadValue extends Error {
	constructor(readonly param: AbiParameter) {
		super('bad_value');
	}
}

async function parseOne(param: AbiParameter, value: unknown): Promise<unknown> {
	const list = /^(.*)\[(\d*)\]$/.exec(param.type);
	if (list) {
		if (!Array.isArray(value) || (list[2] && value.length !== Number(list[2]))) {
			throw new BadValue(param);
		}
		const inner = { ...param, type: list[1] } as AbiParameter;
		return Promise.all(value.map((item) => parseOne(inner, item)));
	}
	if (param.type === 'tuple' && 'components' in param) {
		if (typeof value !== 'object' || value === null) throw new BadValue(param);
		// What is left out of the call must not look like a part of it
		const names = param.components.map(({ name }) => name);
		const fits = Array.isArray(value)
			? value.length === names.length
			: Object.keys(value).every((key) => names.includes(key));
		if (!fits) throw new BadValue(param);
		const parts = param.components.map((part, i) => {
			const found = Array.isArray(value) ? value[i] : (value as Record<string, unknown>)[part.name!];
			return parseOne(part, found);
		});
		const parsed = await Promise.all(parts);
		// viem wants names where there are any
		return param.components.every(({ name }) => name)
			? Object.fromEntries(param.components.map(({ name }, i) => [name, parsed[i]]))
			: parsed;
	}
	if (param.type === 'string') return String(value);
	if (param.type === 'bool') {
		if (value === true || value === 'true') return true;
		if (value === false || value === 'false') return false;
		throw new BadValue(param);
	}
	// JavaScript rounds large numbers that are not in quotes
	if (typeof value === 'number' && !Number.isSafeInteger(value)) throw new BadValue(param);
	const text = String(value ?? '').trim();
	if (param.type === 'address') {
		return (await app.call('readAddress', text)).hex;
	}
	if (/^u?int/.test(param.type)) {
		if (!/^-?\d+$/.test(text)) throw new BadValue(param);
		return BigInt(text);
	}
	if (!/^0x([0-9a-f]{2})*$/i.test(text)) throw new BadValue(param);
	return text;
}

/** Turns the text of each field into a value. Fails with `BadValue`, or with the
 * code of an address. */
export function parseValues(params: readonly AbiParameter[], texts: string[]): Promise<unknown[]> {
	const values = params.map((param, i) => {
		const nested = param.type.endsWith(']') || param.type === 'tuple';
		const value = nested ? parseJson(texts[i] ?? '') : (texts[i] ?? '');
		return parseOne(param, value);
	});
	return Promise.all(values);
}

/** Text for people. Addresses appear like everywhere else on this site. */
async function show(param: AbiParameter, value: unknown): Promise<string> {
	const list = /^(.*)\[\d*\]$/.exec(param.type);
	if (list) {
		const inner = { ...param, type: list[1] } as AbiParameter;
		const items = await Promise.all((value as unknown[]).map((item) => show(inner, item)));
		return `[${items.join(', ')}]`;
	}
	if (param.type === 'tuple' && 'components' in param) {
		const parts = param.components.map(async (part, i) => {
			const found = Array.isArray(value) ? value[i] : (value as Record<string, unknown>)[part.name!];
			const text = await show(part, found);
			return part.name ? `${part.name}: ${text}` : text;
		});
		return `(${(await Promise.all(parts)).join(', ')})`;
	}
	if (param.type === 'address') return (await app.call('readAddress', String(value))).address;
	return String(value);
}

async function showAll(params: readonly AbiParameter[], values: readonly unknown[]) {
	const shown = params.map(async (param, i) => ({
		name: param.name || param.type,
		type: param.type,
		text: await show(param, values[i])
	}));
	return Promise.all(shown);
}

export type Shown = Awaited<ReturnType<typeof showAll>>;

export const encodeCall = (item: AbiFunction, args: unknown[]) =>
	encodeFunctionData({ abi: [item], functionName: item.name, args });

/** Code of a new contract, followed by the arguments of its constructor. */
export const encodeCreate = ({ abi, bytecode }: Compiled, args: unknown[]) =>
	args.length > 0 && abi ? encodeDeployData({ abi, bytecode, args }) : bytecode;

export async function readOutput(item: AbiFunction, output: string): Promise<Shown> {
	const data = withPrefix(output);
	const decoded = decodeFunctionResult({ abi: [item], functionName: item.name, data });
	const values = item.outputs.length === 1 ? [decoded] : ((decoded ?? []) as unknown[]);
	return showAll(item.outputs, values);
}

/** Why a contract has refused something, as well as anybody can tell. */
export async function explainRefusal(
	{ reason, output }: Pick<Answer, 'reason' | 'output'>,
	abi: Abi = TOKEN.abi
): Promise<string> {
	if (reason) return t().contracts.refused(reason);
	if (output) {
		try {
			const { abiItem, args } = decodeErrorResult({ abi, data: withPrefix(output) });
			if (abiItem.type !== 'error') return t().contracts.refusedSilently;
			const shown = await showAll(abiItem.inputs, (args ?? []) as readonly unknown[]);
			const values = shown.map(({ name, text }) => `${name}: ${text}`);
			return t().contracts.refused(`${abiItem.name}(${values.join(', ')})`);
		} catch {
			// An error of another contract
		}
	}
	return t().contracts.refusedSilently;
}

const savedAbi = (address: string | null | undefined): Abi | undefined =>
	settings.stored.contracts.find((contract) => contract.address === address)?.abi;

/** The contracts that every network has. Their code is the one in this repository. */
const SYSTEM_ABIS: Record<string, Abi> = {
	[KISI_NAMES]: names.abi as Abi,
	[KISI_SCHEDULER]: scheduler.abi as Abi,
	[KISI_VRF]: vrf.abi as Abi,
	[MULTI_SEND]: multiSend.abi as Abi
};

/** What is known about a contract of the network, what the user has told this site about
 * any other, or else its verified source code. */
export function abiFor(address: string | null | undefined): Abi | undefined {
	if (!address) return undefined;
	return SYSTEM_ABIS[address] ?? savedAbi(address) ?? kisiscan.abiOf(address);
}

/** Name and arguments of an event. `null` if the interface does not tell. */
export async function explainLog(log: LogView): Promise<{ name: string; args: Shown } | null> {
	if (!savedAbi(log.address)) await kisiscan.ask(log.address);
	for (const abi of [abiFor(log.address), TOKEN.abi]) {
		if (!abi) continue;
		try {
			const topics = log.topics.map(withPrefix) as [Hex, ...Hex[]];
			const data = withPrefix(log.data);
			const { eventName, args } = decodeEventLog({ abi, topics, data });
			const event = abi.find((item) => item.type === 'event' && item.name === eventName);
			if (event?.type !== 'event') continue;
			const values = event.inputs.map(({ name }, i) =>
				Array.isArray(args) ? args[i] : (args as unknown as Record<string, unknown>)[name!]
			);
			return { name: event.name, args: await showAll(event.inputs, values) };
		} catch {
			// Another event
		}
	}
	return null;
}

/** What many contracts have in common. The names of others stay unknown until somebody
 * provides their interface. */
const COMMON = parseAbi([
	// Tokens (ERC-20)
	'function transfer(address to, uint256 value)',
	'function transferFrom(address from, address to, uint256 value)',
	'function approve(address spender, uint256 value)',
	'function increaseAllowance(address spender, uint256 addedValue)',
	'function decreaseAllowance(address spender, uint256 subtractedValue)',
	'function permit(address owner, address spender, uint256 value, uint256 deadline, uint8 v, bytes32 r, bytes32 s)',
	'function mint(address to, uint256 value)',
	'function burn(uint256 value)',
	'function burnFrom(address account, uint256 value)',
	// Collectibles (ERC-721 and ERC-1155)
	'function safeTransferFrom(address from, address to, uint256 tokenId)',
	'function safeTransferFrom(address from, address to, uint256 tokenId, bytes data)',
	'function safeTransferFrom(address from, address to, uint256 id, uint256 value, bytes data)',
	'function safeBatchTransferFrom(address from, address to, uint256[] ids, uint256[] values, bytes data)',
	'function setApprovalForAll(address operator, bool approved)',
	// Who may do what
	'function transferOwnership(address newOwner)',
	'function renounceOwnership()',
	'function grantRole(bytes32 role, address account)',
	'function revokeRole(bytes32 role, address account)',
	'function renounceRole(bytes32 role, address callerConfirmation)',
	'function pause()',
	'function unpause()',
	// Others
	'function deposit()',
	'function withdraw(uint256 amount)',
	'function multicall(bytes[] data)'
]) as Abi;

const bySelector = (abi: Abi) =>
	new Map(functionsOf(abi).map((item) => [toFunctionSelector(item).slice(2), item]));
const common = bySelector(COMMON);

/** Who tells the name of a function: the interface that the user has saved, the verified
 * source code, or only other contracts that usually call it like that. */
type NamedBy = 'system' | 'saved' | 'verified' | 'guessed';

/** The function with this selector. */
function findFunction(
	to: string | null,
	selector: string | null
): { item: AbiFunction; namedBy: NamedBy } | undefined {
	if (!selector) return undefined;
	const abi = abiFor(to);
	const known = abi && bySelector(abi).get(selector);
	if (known) {
		const namedBy = to! in SYSTEM_ABIS ? 'system' : savedAbi(to) ? 'saved' : 'verified';
		return { item: known, namedBy };
	}
	const item = common.get(selector);
	return item && { item, namedBy: 'guessed' };
}

/** Such as `play(uint256 bet)`, or the selector if nobody knows the function. */
export async function nameFunction(contract: string, selector: string): Promise<string> {
	if (!savedAbi(contract)) await kisiscan.ask(contract);
	const found = findFunction(contract, selector);
	return found ? signatureOf(found.item) : `0x${selector}`;
}

const MOVES_TOKENS = functionsOf(COMMON)
	.filter(({ name }) => /^(transfer|approve|increase|safe|setApproval)/.test(name) && !name.endsWith('Ownership'))
	.map((item) => toFunctionSelector(item).slice(2));

/** Whether a function sends tokens, or lets others do that. Which of them the limit of a
 * session covers is in `sessionTargets.ts`. */
export const movesTokens = (selector: string): boolean => MOVES_TOKENS.includes(selector);

/** Such as `0xa9059cbb`. */
export const selectorOf = (item: AbiFunction): string => toFunctionSelector(item);

/** Name of the function that a transaction calls, or its selector. */
export function functionName({ to, selector }: TransactionView): string | null {
	if (!selector) return null;
	return findFunction(to, selector)?.item.name ?? `0x${selector}`;
}

export interface Call {
	item: AbiFunction;
	args: Shown;
	namedBy: NamedBy;
}

/** Function and arguments of a call, in any spelling. `null` if nobody knows them. */
export async function explainCall(to: string | null, input: string): Promise<Call | null> {
	if (to && !savedAbi(to)) await kisiscan.ask(to);
	const found = findFunction(to, input.slice(0, 8).toLowerCase());
	const args = found && (await readInput(found.item, input));
	return args ? { ...found, args } : null;
}

/** The arguments of a call. `null` if another function has the same selector. */
export async function readInput(item: AbiFunction, input: string): Promise<Shown | null> {
	try {
		const { args } = decodeFunctionData({ abi: [item], data: withPrefix(input) });
		return await showAll(item.inputs, (args ?? []) as unknown[]);
	} catch {
		return null;
	}
}

/** The input as contracts read it: a selector, then words of 32 bytes. */
export function wordsOf(input: string): string[] {
	return input.slice(8).match(/.{1,64}/g) ?? [];
}
