export type Hex = `0x${string}`;

/** Something to do on the chain, in the words of EIP-5792. */
export interface Call {
	to: Hex;
	/** In the smallest unit. */
	value?: bigint | Hex;
	data?: Hex;
}

/** An error in the words of EIP-1193. */
export class ProviderError extends Error {
	override name = 'ProviderError';
	constructor(
		readonly code: number,
		message: string,
		readonly data?: unknown
	) {
		super(message);
	}
}

/** How a transaction is sent. */
export interface Sending {
	/** Only validators see it before it is in a block. The user can still change this. */
	private?: boolean;
}

/** The user has said no, or closed the window. */
export const REJECTED = 4001;
/** This site is not connected to the wallet. */
export const UNAUTHORIZED = 4100;
export const UNSUPPORTED = 4200;
/** The browser did not allow a window. */
export const BLOCKED = -32002;
