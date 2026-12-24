/** What nodes and the signaling room tell each other, as JSON over WebSocket. */

export const NODE_KINDS = ['phone', 'web', 'server'] as const;
export type NodeKind = (typeof NODE_KINDS)[number];

export type ToRoom =
	/** Asks for other nodes to connect to. */
	{ type: 'find' } | { type: 'relay'; to: string; data: unknown };

export type FromRoom =
	| { type: 'welcome'; id: string; peers: string[] }
	| { type: 'peers'; peers: string[] }
	| { type: 'relay'; from: string; data: unknown }
	/** The receiver of a relayed message has left. */
	| { type: 'gone'; id: string };

/** A city on the map. */
export interface Place {
	city: string;
	/** ISO 3166-1 code, such as `ID`. */
	country: string;
	latitude: number;
	longitude: number;
	nodes: Record<NodeKind, number>;
}
