/** Names that end in .kisi, see kips/kip-14.md and contracts/src/KisiNames.sol: the words
 * that people type, the words that the contract keeps, and the calls of the contract. */
import {
	decodeFunctionResult,
	encodeAbiParameters,
	encodeFunctionData,
	hexToString,
	keccak256,
	parseAbi,
	stringToHex,
	type Hex
} from 'viem';

export const SUFFIX = '.kisi';
export const MOST_YEARS = 10;
/** A name can only be renewed for this long after its end, in seconds. */
export const GRACE_SECONDS = 30 * 86_400;
/** A commitment is good for this long, in seconds. */
export const COMMITMENT_SECONDS = 86_400;

/** Names that would help thieves. */
export const RESERVED = [
	'admin', 'administrator', 'community', 'explorer', 'faucet', 'foundation', 'help', 'kisi',
	'kisinode', 'kisiscan', 'node', 'official', 'root', 'security', 'staking', 'support', 'system',
	'team', 'treasury', 'validator', 'wallet'
];

export type BadForm = 'name_short' | 'name_long' | 'name_letters' | 'name_hyphen';

/** Whether a text is meant as a name, and not as an address or a contact. */
export const isName = (text: string): boolean => text.trim().toLowerCase().endsWith(SUFFIX);

/** The part before `.kisi` that the contract knows, or why it cannot be a name. The suffix
 * is optional here. */
export function labelOf(text: string): { label: string; problem?: BadForm } {
	const typed = text.trim().toLowerCase();
	const label = typed.endsWith(SUFFIX) ? typed.slice(0, -SUFFIX.length) : typed;
	let problem: BadForm | undefined;
	if (!/^[a-z0-9-]*$/.test(label)) problem = 'name_letters';
	else if (label.startsWith('-') || label.endsWith('-') || label.includes('--')) problem = 'name_hyphen';
	else if (label.length < 3) problem = 'name_short';
	else if (label.length > 32) problem = 'name_long';
	return { label, problem };
}

export const fullName = (label: string): string => label + SUFFIX;

export const isReserved = (label: string): boolean => RESERVED.includes(label);

/** Rent in the smallest unit of KISI. */
export function priceOf(label: string, years: number): bigint {
	const perYear = label.length === 3 ? 500n : label.length === 4 ? 100n : 5n;
	return perYear * BigInt(years) * 10n ** 18n;
}

/** The characters in ASCII, then zeros. */
export const wordOf = (label: string): Hex => stringToHex(label, { size: 32 });

export const labelIn = (word: Hex): string => hexToString(word, { size: 32 });

export const NAMES_ABI = parseAbi([
	'function record(bytes32 name) view returns (address owner, uint256 end)',
	'function available(bytes32 name) view returns (bool)',
	'function resolve(bytes32 name) view returns (address)',
	'function nameOf(address account) view returns (bytes32)',
	'function commit(bytes32 commitment)',
	'function register(bytes32 name, address owner, uint8 numYears, bytes32 secret) payable',
	'function renew(bytes32 name, uint8 numYears) payable',
	'function setTarget(bytes32 name, address target)',
	'function transfer(bytes32 name, address to)',
	'function setPrimary(bytes32 name)',
	'event Registered(bytes32 indexed name, address indexed owner, uint256 end, uint256 paid)',
	'event Transferred(bytes32 indexed name, address indexed from, address indexed to)',
	'error BadName()',
	'error Reserved()',
	'error BadYears()',
	'error BadOwner()',
	'error AlreadyCommitted()',
	'error NoCommitment()',
	'error CommitmentTooNew(uint256 readyAt)',
	'error Taken()',
	'error NotRegistered()',
	'error TooFarAhead()',
	'error PaidTooLittle(uint256 cost)',
	'error NotOwner()',
	'error NotYourName()'
]);

type Function = 'record' | 'available' | 'resolve' | 'nameOf' | 'commit' | 'register' | 'renew' | 'setTarget' | 'transfer' | 'setPrimary';

/** Input of a call. */
export const callData = (functionName: Function, args: readonly unknown[]): Hex =>
	encodeFunctionData({ abi: NAMES_ABI, functionName, args } as Parameters<typeof encodeFunctionData>[0]);

export const readData = (functionName: Function, output: string): unknown =>
	decodeFunctionResult({ abi: NAMES_ABI, functionName, data: `0x${output}` } as Parameters<
		typeof decodeFunctionResult
	>[0]);

/** What `commit` gets, so that nobody learns the name before it is registered. */
export function commitmentOf(label: string, owner: Hex, secret: Hex): Hex {
	const types = [{ type: 'bytes32' }, { type: 'address' }, { type: 'bytes32' }] as const;
	return keccak256(encodeAbiParameters(types, [wordOf(label), owner, secret]));
}
