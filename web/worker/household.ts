/** What limits count as one visitor: an IPv4 address, or a /64 of IPv6, which is usually one
 * customer with more addresses than anybody could count. The nodes do the same. */
export function household(ip: string | null): string {
	if (!ip) return 'unknown';
	if (!ip.includes(':')) return ip;
	// IPv4 inside of IPv6
	const inside = /^::ffff:(\d+\.\d+\.\d+\.\d+)$/i.exec(ip);
	if (inside) return inside[1];
	const [start, end] = ip.toLowerCase().split('::');
	const parts = start ? start.split(':') : [];
	if (end !== undefined) {
		const rest = end ? end.split(':') : [];
		while (parts.length + rest.length < 8) parts.push('0');
		parts.push(...rest);
	}
	const first = parts.slice(0, 4).map((part) => part.replace(/^0+(?=.)/, ''));
	return `${first.join(':')}::/64`;
}
