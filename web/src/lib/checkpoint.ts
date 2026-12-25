/** A block that belongs to the chain for sure. Devices that were never connected cannot
 * find out about that by themselves, see docs/CONSENSUS.md. */
export interface Checkpoint {
	/** Height and id, such as `1200:9f86d0…`. */
	block: string;
	/** Unix time in seconds at which it was one of the newest. */
	seen: number;
}
