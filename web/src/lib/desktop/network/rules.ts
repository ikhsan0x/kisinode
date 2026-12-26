/** The answer of `kisi_getRules`, see kips/kip-8.md. Numbers are in hexadecimal. */
export interface NetworkRules {
	/** For the next block. */
	rules: Rules;
	upgrades: Upgrade[];
}

interface Rules {
	gasLimit: string;
	gasTarget: string;
	maxBlockSize: string;
	minBaseFee: string;
	slotSeconds: string;
}

export interface Upgrade {
	slot: string;
	/** Unix time in seconds. */
	time: string;
	active: boolean;
	contracts: boolean;
	extended: boolean;
	staking: boolean;
	/** Missing if they stay the same. */
	rules: Rules | null;
}
