// Which parts of a browser test to run. CI divides them among several machines.

/**
 * `wanted` is missing (everything), the name of a part, or `2/3` for the second of three
 * shares that take about as long. `seconds` has every part with its usual time, so a new part
 * is always in one of the shares. Returns names in their usual order.
 */
export function choose(seconds, wanted) {
	const names = Object.keys(seconds);
	if (!wanted) return names;
	const [, share, of] = (/^(\d+)\/(\d+)$/.exec(wanted) ?? []).map(Number);
	if (!of) {
		if (!names.includes(wanted)) throw new Error(`there is no part ${wanted}, only ${names.join(', ')}`);
		return [wanted];
	}
	if (share < 1 || share > of) throw new Error(`there is no share ${wanted}`);
	// The longest first, each to whoever has the least so far
	const shares = Array.from({ length: of }, () => ({ total: 0, names: [] }));
	for (const name of names.toSorted((a, b) => seconds[b] - seconds[a])) {
		const least = shares.reduce((a, b) => (b.total < a.total ? b : a));
		least.total += seconds[name];
		least.names.push(name);
	}
	return names.filter((name) => shares[share - 1].names.includes(name));
}
