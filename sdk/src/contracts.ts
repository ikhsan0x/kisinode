/**
 * The contracts that every network has at the same address, and names that end in .kisi.
 *
 * Apart from `wrappedKisi`, `multicall3` and `create2Factory`, they exist only on a network
 * after its upgrade with services, see kips/kip-10.md. Without them, names are not found,
 * and a call with a value would send KISI to an address without code. Check `eth_getCode`.
 */
import { RPC } from './network';
import { client } from './rpc';
import type { Hex } from './types';

export const addresses = {
	multicall3: '0xcA11bde05977b3631167028862bE2a173976CA11',
	create2Factory: '0x4e59b44847b379578588920cA78FbF26c0B4956C',
	wrappedKisi: '0x4b49534900000000000000000000000000000001',
	multiSend: '0x4b49534900000000000000000000000000000002',
	vrf: '0x4b49534900000000000000000000000000000003',
	scheduler: '0x4b49534900000000000000000000000000000004',
	names: '0x4b49534900000000000000000000000000000005',
	createx: '0xba5Ed099633D3B313e4D5F7bdc1305d3c28ba5Ed'
} as const;

/** A name and where it leads. Show both: letters can look alike, and names change hands. */
export interface Named {
	/** Such as `budi.kisi`. */
	name: string;
	address: Hex;
}

const SUFFIX = '.kisi';
/** The rules of the contract: a-z, 0-9 and "-", no hyphen at an end or next to another one. */
const LABEL = /^(?=.{3,32}$)[a-z0-9]+(-[a-z0-9]+)*$/;
const RESOLVE = '0x5c23bdf5';
const NAME_OF = '0xf5c57382';

/** The word of 32 bytes of the contract, for `budi` or `budi.kisi`, or nothing if it is
 * not a name. */
export function nameWord(name: string): Hex | undefined {
	// Not `toLowerCase`, which also turns some other letters into these
	const lower = name.replace(/[A-Z]/g, (letter) => letter.toLowerCase());
	const label = lower.endsWith(SUFFIX) ? lower.slice(0, -SUFFIX.length) : lower;
	if (!LABEL.test(label)) return undefined;
	const hex = Array.from(label, (letter) => letter.charCodeAt(0).toString(16)).join('');
	return `0x${hex.padEnd(64, '0')}`;
}

/** The other way around: `budi.kisi` for a word of the contract, or nothing. */
export function readName(word: Hex): string | undefined {
	const bytes = /^0x((?:[0-9a-f]{2})*?)(?:00)*$/i.exec(word)?.[1];
	if (word.length !== 66 || !bytes) return undefined;
	const label = String.fromCharCode(...bytes.match(/../g)!.map((pair) => parseInt(pair, 16)));
	return LABEL.test(label) ? label + SUFFIX : undefined;
}

/** A network without the contract answers with nothing. */
async function askNames(data: string, rpc: string): Promise<Hex | undefined> {
	const answer = await client(rpc)<Hex>('eth_call', { to: addresses.names, data }, 'latest');
	return answer.length === 66 && BigInt(answer) !== 0n ? answer : undefined;
}

/** Where a name leads now. Ask again before every payment, because it can change. */
export async function resolveName(name: string, rpc = RPC as string): Promise<Named | undefined> {
	const word = nameWord(name);
	if (!word) return undefined;
	const answer = await askNames(RESOLVE + word.slice(2), rpc);
	return answer && { name: readName(word)!, address: `0x${answer.slice(-40)}` };
}

/** The name that others should see for an address. The contract only answers with a name
 * that leads to this address. */
export async function nameOf(address: Hex, rpc = RPC as string): Promise<Named | undefined> {
	if (!/^0x[0-9a-f]{40}$/i.test(address)) return undefined;
	const word = await askNames(NAME_OF + address.slice(2).padStart(64, '0'), rpc);
	const name = word && readName(word);
	return name ? { name, address } : undefined;
}

export const multiSendAbi = [
	{ type: 'error', name: 'LengthsDiffer', inputs: [] },
	{ type: 'error', name: 'NotAToken', inputs: [{ name: 'token', type: 'address' }] },
	{ type: 'error', name: 'PaymentRefused', inputs: [{ name: 'recipient', type: 'address' }] },
	{ type: 'error', name: 'TokenFailed', inputs: [{ name: 'token', type: 'address' }] },
	{ type: 'function', name: 'disperseEther', inputs: [{ name: 'recipients', type: 'address[]' }, { name: 'values', type: 'uint256[]' }], outputs: [], stateMutability: 'payable' },
	{ type: 'function', name: 'disperseToken', inputs: [{ name: 'token', type: 'address' }, { name: 'recipients', type: 'address[]' }, { name: 'values', type: 'uint256[]' }], outputs: [], stateMutability: 'nonpayable' },
	{ type: 'function', name: 'disperseTokenSimple', inputs: [{ name: 'token', type: 'address' }, { name: 'recipients', type: 'address[]' }, { name: 'values', type: 'uint256[]' }], outputs: [], stateMutability: 'nonpayable' }
] as const;

export const vrfAbi = [
	{ type: 'error', name: 'BadGasLimit', inputs: [] },
	{ type: 'error', name: 'BadNumWords', inputs: [] },
	{ type: 'error', name: 'BadValidators', inputs: [] },
	{ type: 'error', name: 'NotSystem', inputs: [] },
	{ type: 'error', name: 'NothingToClaim', inputs: [] },
	{ type: 'error', name: 'PaidTooLittle', inputs: [{ name: 'price', type: 'uint256' }] },
	{ type: 'error', name: 'PaymentRefused', inputs: [] },
	{ type: 'error', name: 'TooManyRequests', inputs: [] },
	{ type: 'event', name: 'Claimed', inputs: [{ name: 'requester', type: 'address', indexed: true }, { name: 'to', type: 'address', indexed: true }, { name: 'amount', type: 'uint256', indexed: false }] },
	{ type: 'event', name: 'Expired', inputs: [{ name: 'id', type: 'uint256', indexed: true }, { name: 'requester', type: 'address', indexed: true }, { name: 'price', type: 'uint256', indexed: false }] },
	{ type: 'event', name: 'Fulfilled', inputs: [{ name: 'id', type: 'uint256', indexed: true }, { name: 'decidedBy', type: 'uint256', indexed: false }, { name: 'mix', type: 'bytes32', indexed: false }, { name: 'success', type: 'bool', indexed: false }] },
	{ type: 'event', name: 'Requested', inputs: [{ name: 'id', type: 'uint256', indexed: true }, { name: 'requester', type: 'address', indexed: true }, { name: 'numWords', type: 'uint32', indexed: false }, { name: 'callbackGasLimit', type: 'uint32', indexed: false }, { name: 'validators', type: 'uint8', indexed: false }, { name: 'price', type: 'uint256', indexed: false }] },
	{ type: 'function', name: 'claim', inputs: [{ name: 'to', type: 'address' }], outputs: [], stateMutability: 'nonpayable' },
	{ type: 'function', name: 'getRequest', inputs: [{ name: 'id', type: 'uint256' }], outputs: [{ name: 'requester', type: 'address' }, { name: 'height', type: 'uint64' }, { name: 'numWords', type: 'uint32' }, { name: 'callbackGasLimit', type: 'uint32' }, { name: 'price', type: 'uint256' }], stateMutability: 'view' },
	{ type: 'function', name: 'refunds', inputs: [{ name: 'requester', type: 'address' }], outputs: [{ name: '', type: 'uint256' }], stateMutability: 'view' },
	{ type: 'function', name: 'requestPrice', inputs: [{ name: 'numWords', type: 'uint32' }, { name: 'callbackGasLimit', type: 'uint32' }], outputs: [{ name: '', type: 'uint256' }], stateMutability: 'view' },
	{ type: 'function', name: 'requestRandomWords', inputs: [{ name: 'numWords', type: 'uint32' }, { name: 'callbackGasLimit', type: 'uint32' }, { name: 'validators', type: 'uint8' }], outputs: [{ name: 'id', type: 'uint256' }], stateMutability: 'payable' },
	{ type: 'function', name: 'waiting', inputs: [], outputs: [{ name: '', type: 'uint256' }], stateMutability: 'view' },
	{ type: 'function', name: 'waitingOf', inputs: [{ name: 'requester', type: 'address' }], outputs: [{ name: '', type: 'uint256' }], stateMutability: 'view' }
] as const;

export const schedulerAbi = [
	{ type: 'error', name: 'BadGasLimit', inputs: [] },
	{ type: 'error', name: 'BadInterval', inputs: [] },
	{ type: 'error', name: 'BadStart', inputs: [] },
	{ type: 'error', name: 'BadTarget', inputs: [] },
	{ type: 'error', name: 'DataTooLong', inputs: [] },
	{ type: 'error', name: 'DepositTooLarge', inputs: [] },
	{ type: 'error', name: 'DepositTooSmall', inputs: [{ name: 'needed', type: 'uint256' }] },
	{ type: 'error', name: 'NoSuchJob', inputs: [] },
	{ type: 'error', name: 'NotOwner', inputs: [] },
	{ type: 'error', name: 'NotSystem', inputs: [] },
	{ type: 'error', name: 'NothingToClaim', inputs: [] },
	{ type: 'error', name: 'PaymentRefused', inputs: [] },
	{ type: 'error', name: 'Running', inputs: [] },
	{ type: 'error', name: 'TooManyJobs', inputs: [] },
	{ type: 'event', name: 'Cancelled', inputs: [{ name: 'id', type: 'uint256', indexed: true }, { name: 'rest', type: 'uint256', indexed: false }] },
	{ type: 'event', name: 'Claimed', inputs: [{ name: 'owner', type: 'address', indexed: true }, { name: 'to', type: 'address', indexed: true }, { name: 'amount', type: 'uint256', indexed: false }] },
	{ type: 'event', name: 'Ended', inputs: [{ name: 'id', type: 'uint256', indexed: true }, { name: 'rest', type: 'uint256', indexed: false }] },
	{ type: 'event', name: 'Paused', inputs: [{ name: 'id', type: 'uint256', indexed: true }] },
	{ type: 'event', name: 'Ran', inputs: [{ name: 'id', type: 'uint256', indexed: true }, { name: 'success', type: 'bool', indexed: false }, { name: 'fee', type: 'uint256', indexed: false }] },
	{ type: 'event', name: 'Resumed', inputs: [{ name: 'id', type: 'uint256', indexed: true }, { name: 'nextTime', type: 'uint256', indexed: false }] },
	{ type: 'event', name: 'Scheduled', inputs: [{ name: 'id', type: 'uint256', indexed: true }, { name: 'owner', type: 'address', indexed: true }, { name: 'target', type: 'address', indexed: true }, { name: 'start', type: 'uint256', indexed: false }, { name: 'interval', type: 'uint256', indexed: false }, { name: 'runs', type: 'uint256', indexed: false }] },
	{ type: 'event', name: 'ToppedUp', inputs: [{ name: 'id', type: 'uint256', indexed: true }, { name: 'from', type: 'address', indexed: true }, { name: 'amount', type: 'uint256', indexed: false }] },
	{ type: 'function', name: 'cancel', inputs: [{ name: 'id', type: 'uint256' }], outputs: [], stateMutability: 'nonpayable' },
	{ type: 'function', name: 'claim', inputs: [{ name: 'to', type: 'address' }], outputs: [], stateMutability: 'nonpayable' },
	{ type: 'function', name: 'currentJob', inputs: [], outputs: [{ name: 'id', type: 'uint256' }, { name: 'owner', type: 'address' }], stateMutability: 'view' },
	{ type: 'function', name: 'job', inputs: [{ name: 'id', type: 'uint256' }], outputs: [{ name: '', type: 'tuple', components: [{ name: 'owner', type: 'address' }, { name: 'target', type: 'address' }, { name: 'data', type: 'bytes' }, { name: 'value', type: 'uint96' }, { name: 'gasLimit', type: 'uint32' }, { name: 'interval', type: 'uint32' }, { name: 'runs', type: 'uint32' }, { name: 'nextTime', type: 'uint64' }, { name: 'deposit', type: 'uint128' }, { name: 'failures', type: 'uint8' }, { name: 'paused', type: 'bool' }] }], stateMutability: 'view' },
	{ type: 'function', name: 'jobsOf', inputs: [{ name: 'owner', type: 'address' }, { name: 'offset', type: 'uint256' }, { name: 'limit', type: 'uint256' }], outputs: [{ name: 'ids', type: 'uint256[]' }], stateMutability: 'view' },
	{ type: 'function', name: 'nextTime', inputs: [], outputs: [{ name: '', type: 'uint256' }], stateMutability: 'view' },
	{ type: 'function', name: 'refunds', inputs: [{ name: 'owner', type: 'address' }], outputs: [{ name: '', type: 'uint256' }], stateMutability: 'view' },
	{ type: 'function', name: 'runCost', inputs: [{ name: 'id', type: 'uint256' }], outputs: [{ name: '', type: 'uint256' }], stateMutability: 'view' },
	{ type: 'function', name: 'schedule', inputs: [{ name: 'target', type: 'address' }, { name: 'data', type: 'bytes' }, { name: 'value', type: 'uint96' }, { name: 'gasLimit', type: 'uint32' }, { name: 'start', type: 'uint64' }, { name: 'interval', type: 'uint32' }, { name: 'runs', type: 'uint32' }], outputs: [{ name: 'id', type: 'uint256' }], stateMutability: 'payable' },
	{ type: 'function', name: 'topUp', inputs: [{ name: 'id', type: 'uint256' }], outputs: [], stateMutability: 'payable' }
] as const;

export const namesAbi = [
	{ type: 'error', name: 'AlreadyCommitted', inputs: [] },
	{ type: 'error', name: 'BadName', inputs: [] },
	{ type: 'error', name: 'BadOwner', inputs: [] },
	{ type: 'error', name: 'BadYears', inputs: [] },
	{ type: 'error', name: 'CommitmentTooNew', inputs: [{ name: 'readyAt', type: 'uint256' }] },
	{ type: 'error', name: 'NoCommitment', inputs: [] },
	{ type: 'error', name: 'NoPool', inputs: [] },
	{ type: 'error', name: 'NotOwner', inputs: [] },
	{ type: 'error', name: 'NotRegistered', inputs: [] },
	{ type: 'error', name: 'NotYourName', inputs: [] },
	{ type: 'error', name: 'PaidTooLittle', inputs: [{ name: 'cost', type: 'uint256' }] },
	{ type: 'error', name: 'PaymentRefused', inputs: [] },
	{ type: 'error', name: 'Reserved', inputs: [] },
	{ type: 'error', name: 'Taken', inputs: [] },
	{ type: 'error', name: 'TooFarAhead', inputs: [] },
	{ type: 'event', name: 'Committed', inputs: [{ name: 'commitment', type: 'bytes32', indexed: true }] },
	{ type: 'event', name: 'PrimarySet', inputs: [{ name: 'account', type: 'address', indexed: true }, { name: 'name', type: 'bytes32', indexed: true }] },
	{ type: 'event', name: 'Registered', inputs: [{ name: 'name', type: 'bytes32', indexed: true }, { name: 'owner', type: 'address', indexed: true }, { name: 'end', type: 'uint256', indexed: false }, { name: 'paid', type: 'uint256', indexed: false }] },
	{ type: 'event', name: 'Renewed', inputs: [{ name: 'name', type: 'bytes32', indexed: true }, { name: 'end', type: 'uint256', indexed: false }, { name: 'paid', type: 'uint256', indexed: false }] },
	{ type: 'event', name: 'TargetSet', inputs: [{ name: 'name', type: 'bytes32', indexed: true }, { name: 'target', type: 'address', indexed: true }] },
	{ type: 'event', name: 'Transferred', inputs: [{ name: 'name', type: 'bytes32', indexed: true }, { name: 'from', type: 'address', indexed: true }, { name: 'to', type: 'address', indexed: true }] },
	{ type: 'function', name: 'available', inputs: [{ name: 'name', type: 'bytes32' }], outputs: [{ name: '', type: 'bool' }], stateMutability: 'view' },
	{ type: 'function', name: 'commit', inputs: [{ name: 'commitment', type: 'bytes32' }], outputs: [], stateMutability: 'nonpayable' },
	{ type: 'function', name: 'commitmentOf', inputs: [{ name: 'name', type: 'bytes32' }, { name: 'owner', type: 'address' }, { name: 'secret', type: 'bytes32' }], outputs: [{ name: '', type: 'bytes32' }], stateMutability: 'pure' },
	{ type: 'function', name: 'communityPool', inputs: [], outputs: [{ name: '', type: 'address' }], stateMutability: 'view' },
	{ type: 'function', name: 'nameOf', inputs: [{ name: 'account', type: 'address' }], outputs: [{ name: '', type: 'bytes32' }], stateMutability: 'view' },
	{ type: 'function', name: 'price', inputs: [{ name: 'name', type: 'bytes32' }, { name: 'numYears', type: 'uint8' }], outputs: [{ name: '', type: 'uint256' }], stateMutability: 'pure' },
	{ type: 'function', name: 'record', inputs: [{ name: 'name', type: 'bytes32' }], outputs: [{ name: 'owner', type: 'address' }, { name: 'end', type: 'uint256' }], stateMutability: 'view' },
	{ type: 'function', name: 'register', inputs: [{ name: 'name', type: 'bytes32' }, { name: 'owner', type: 'address' }, { name: 'numYears', type: 'uint8' }, { name: 'secret', type: 'bytes32' }], outputs: [], stateMutability: 'payable' },
	{ type: 'function', name: 'renew', inputs: [{ name: 'name', type: 'bytes32' }, { name: 'numYears', type: 'uint8' }], outputs: [], stateMutability: 'payable' },
	{ type: 'function', name: 'resolve', inputs: [{ name: 'name', type: 'bytes32' }], outputs: [{ name: '', type: 'address' }], stateMutability: 'view' },
	{ type: 'function', name: 'setPrimary', inputs: [{ name: 'name', type: 'bytes32' }], outputs: [], stateMutability: 'nonpayable' },
	{ type: 'function', name: 'setTarget', inputs: [{ name: 'name', type: 'bytes32' }, { name: 'target', type: 'address' }], outputs: [], stateMutability: 'nonpayable' },
	{ type: 'function', name: 'transfer', inputs: [{ name: 'name', type: 'bytes32' }, { name: 'to', type: 'address' }], outputs: [], stateMutability: 'nonpayable' }
] as const;

export const wrappedKisiAbi = [
	{ type: 'error', name: 'InsufficientAllowance', inputs: [] },
	{ type: 'error', name: 'InsufficientBalance', inputs: [] },
	{ type: 'error', name: 'PaymentRefused', inputs: [] },
	{ type: 'event', name: 'Approval', inputs: [{ name: 'owner', type: 'address', indexed: true }, { name: 'spender', type: 'address', indexed: true }, { name: 'value', type: 'uint256', indexed: false }] },
	{ type: 'event', name: 'Transfer', inputs: [{ name: 'from', type: 'address', indexed: true }, { name: 'to', type: 'address', indexed: true }, { name: 'value', type: 'uint256', indexed: false }] },
	{ type: 'function', name: 'allowance', inputs: [{ name: 'owner', type: 'address' }, { name: 'spender', type: 'address' }], outputs: [{ name: '', type: 'uint256' }], stateMutability: 'view' },
	{ type: 'function', name: 'approve', inputs: [{ name: 'spender', type: 'address' }, { name: 'value', type: 'uint256' }], outputs: [{ name: '', type: 'bool' }], stateMutability: 'nonpayable' },
	{ type: 'function', name: 'balanceOf', inputs: [{ name: 'owner', type: 'address' }], outputs: [{ name: '', type: 'uint256' }], stateMutability: 'view' },
	{ type: 'function', name: 'decimals', inputs: [], outputs: [{ name: '', type: 'uint8' }], stateMutability: 'view' },
	{ type: 'function', name: 'deposit', inputs: [], outputs: [], stateMutability: 'payable' },
	{ type: 'function', name: 'name', inputs: [], outputs: [{ name: '', type: 'string' }], stateMutability: 'view' },
	{ type: 'function', name: 'symbol', inputs: [], outputs: [{ name: '', type: 'string' }], stateMutability: 'view' },
	{ type: 'function', name: 'totalSupply', inputs: [], outputs: [{ name: '', type: 'uint256' }], stateMutability: 'view' },
	{ type: 'function', name: 'transfer', inputs: [{ name: 'to', type: 'address' }, { name: 'value', type: 'uint256' }], outputs: [{ name: '', type: 'bool' }], stateMutability: 'nonpayable' },
	{ type: 'function', name: 'transferFrom', inputs: [{ name: 'from', type: 'address' }, { name: 'to', type: 'address' }, { name: 'value', type: 'uint256' }], outputs: [{ name: '', type: 'bool' }], stateMutability: 'nonpayable' },
	{ type: 'function', name: 'withdraw', inputs: [{ name: 'value', type: 'uint256' }], outputs: [], stateMutability: 'nonpayable' },
	{ type: 'receive', stateMutability: 'payable' }
] as const;

/** Only CREATE3. The whole contract is on every chain at this address. */
export const createxAbi = [
	{ type: 'error', name: 'FailedContractCreation', inputs: [{ name: 'emitter', type: 'address' }] },
	{ type: 'event', name: 'Create3ProxyContractCreation', inputs: [{ name: 'newContract', type: 'address', indexed: true }, { name: 'salt', type: 'bytes32', indexed: true }] },
	{ type: 'event', name: 'ContractCreation', inputs: [{ name: 'newContract', type: 'address', indexed: true }] },
	{ type: 'function', name: 'deployCreate3', inputs: [{ name: 'salt', type: 'bytes32' }, { name: 'initCode', type: 'bytes' }], outputs: [{ name: 'newContract', type: 'address' }], stateMutability: 'payable' }
] as const;
