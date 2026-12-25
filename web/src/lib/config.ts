/** `static/network.json`. Which network this site belongs to, and how to join. */
export interface NetworkConfig {
	/** The same content as `genesis.json` of a server, or `null` before launch. */
	genesis: object | null;
	/** Changes of the rules since then, oldest first. */
	upgrades: object[];
	/** Servers that are always tried, such as `wss://node.example.com`. */
	nodes: string[];
	/** Site that gives a few KISI to new users. Missing while there is none. */
	faucet?: string;
	/** KisiScan, which knows the names of verified contracts. */
	explorer?: string;
	/** Tell a browser its public address, so that others can reach it. */
	iceServers: RTCIceServer[];
}

export async function loadConfig(): Promise<NetworkConfig> {
	const response = await fetch('/network.json', { cache: 'no-cache' });
	if (!response.ok) throw new Error('network');
	return (await response.json()) as NetworkConfig;
}
