/** What the node answers. Mirrors `node/src/dashboard/state.rs`. Amounts are in the smallest
 * unit, times in Unix seconds. */
export type Phase =
	| 'none'
	| 'idle'
	| 'waits'
	| 'listening'
	| 'votes'
	| 'leaving'
	| 'stopped'
	| 'sameKey'
	| 'banned';

export interface State {
	version: string;
	now: number;
	node: {
		height: number;
		blockTime: number;
		peers: number;
		syncing: boolean;
		outdated: boolean;
		slotSeconds: number;
	};
	/** `null` if the node runs without one. */
	wallet: { address: string; balance: string } | null;
	phase: Phase;
	validator: {
		/** Everything at this validator. */
		stake: string;
		/** The part of this wallet. */
		own: string;
		commission: number;
		votesPercent: number;
		built?: number;
	} | null;
	unbonding: { amount: string; ready: number }[];
	staking: {
		minStake: string;
		registrationFee: string;
		/** Of all validators that vote now. */
		activeStake: string;
		dailyRewards: string;
		rewardsFrom: number | null;
		nextPeriod: number;
		periodSeconds: number;
		unbondingSeconds: number;
	};
	machine: {
		cpu: number | null;
		cores: number;
		memoryUsed: number;
		memoryTotal: number;
		diskUsed: number;
		diskTotal: number;
		nodeMemory: number;
		uptime: number;
	} | null;
	/** Of this address. `null` if it has no name, because passkeys need one. */
	passkeys: { id: string; name: string; added: number }[] | null;
	last: {
		kind: Action['kind'];
		state: 'waiting' | 'done' | 'failed';
		id: string;
		height?: number;
		message?: string;
		time: number;
	} | null;
}

/** None of them can send KISI to somebody else, and none ever should. */
export type Action =
	| { kind: 'register'; amount: string; commission: number }
	| { kind: 'add'; amount: string }
	| { kind: 'withdraw'; amount: string | null }
	| { kind: 'claim' }
	| { kind: 'stop' }
	| { kind: 'start' };

/** The answer of a passkey, in base64url. */
export interface Assertion {
	id: string;
	clientData: string;
	authenticatorData: string;
	signature: string;
}

/** Every action needs one as soon as there is a passkey. */
export type Proof = { passkey: Assertion } | { code: string };

/** From KisiScan, which knows the whole history. See kips/kip-9.md. */
export interface Uptime {
	day: number | null;
	week: number | null;
	month: number | null;
	/** One letter per hour, the oldest first: `1` checked in, `0` missed, `-` not a validator
	 * yet, `?` still possible. */
	hours: string;
}
