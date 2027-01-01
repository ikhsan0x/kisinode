/** The price changes with every block, and a contract can need more gas than a moment ago.
 * Three blocks in a row raise the price by less than half. */
export function compareFee(now: string, shown?: string): void {
	if (shown !== undefined && Number(now) > Number(shown) * 1.5) throw new Error('fee_risen');
}
