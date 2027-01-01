import type { Checkpoint } from './checkpoint';

/** `static/network.json`. Which network this site belongs to, and how to join. */
export interface NetworkConfig {
	/** The same content as `genesis.json` of a server, or `null` before launch. */
	genesis: object | null;
	/** Changes of the rules since then, oldest first. */
	upgrades: object[];
	/** Servers that are always tried, such as `wss://node.example.com`. */
	nodes: string[];
	/** A block of the chain, for the case that the site cannot tell a newer one. Missing on
	 * networks that are still new. */
	checkpoint?: Checkpoint;
	/** How many blocks a new device checks itself, before it prefers to start with a
	 * snapshot. Only set in tests. */
	mostMissing?: number;
	/** Site that gives a few KISI to new users. Missing while there is none. */
	faucet?: string;
	/** KisiScan, which knows the names of verified contracts. */
	explorer?: string;
	/** JSON-RPC of a node, for the window in which other websites ask for something. */
	rpc?: string;
	/** Contracts for tokens, shared wallets and proofs, see kips/kip-16.md to 18. Missing on
	 * networks without them. */
	kit?: KitAddresses;
	/** Tell a browser its public address, so that others can reach it. */
	iceServers: RTCIceServer[];
}

export interface KitAddresses {
	/** `KisiFactory`, `SharedWalletFactory` and `KisiProofs`, as `0x...`. */
	tokens: `0x${string}`;
	wallets: `0x${string}`;
	proofs: `0x${string}`;
}

export async function loadConfig(): Promise<NetworkConfig> {
	const response = await fetch('/network.json', { cache: 'no-cache' });
	if (!response.ok) throw new Error('network');
	return (await response.json()) as NetworkConfig;
}

/** The newest checkpoint that this site knows. It is as trustworthy as the code of this
 * page, which comes from the same place. */
export async function loadCheckpoint(network: string, config: NetworkConfig): Promise<Checkpoint | undefined> {
	try {
		const response = await fetch(`/api/checkpoint?network=${network}`, {
			signal: AbortSignal.timeout(10_000)
		});
		if (response.status === 200) return (await response.json()) as Checkpoint;
	} catch {
		// Offline, or the servers do not answer
	}
	return config.checkpoint;
}
