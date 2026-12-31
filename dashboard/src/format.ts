/** Amounts are whole numbers in the smallest unit, and never become JavaScript numbers. */
const DECIMALS = 18;

/** Reads what somebody typed, with a point or a comma before the decimals. `null` if it is
 * not an amount. */
export function parseAmount(text: string): bigint | null {
	const match = text.trim().match(/^(\d+)(?:[.,](\d{1,18}))?$/);
	if (!match) return null;
	return BigInt(match[1] + (match[2] ?? '').padEnd(DECIMALS, '0'));
}

/** Cuts what is behind `digits` decimals, so that nobody sees more than there is. */
export function formatAmount(units: string | bigint, locale: string, digits = 2): string {
	const value = BigInt(units);
	const one = 10n ** BigInt(DECIMALS);
	const whole = new Intl.NumberFormat(locale).format(value / one);
	const rest = (value % one).toString().padStart(DECIMALS, '0').slice(0, digits).replace(/0+$/, '');
	const point = (1.5).toLocaleString(locale)[1];
	return rest ? whole + point + rest : whole;
}

/** Without separators, for a field. */
export function plainAmount(units: bigint, locale: string): string {
	const digits = units.toString().padStart(DECIMALS + 1, '0');
	const rest = digits.slice(-DECIMALS).replace(/0+$/, '');
	return digits.slice(0, -DECIMALS) + (rest && (1.5).toLocaleString(locale)[1] + rest);
}

export function formatPercent(share: number, locale: string, digits = 1): string {
	return new Intl.NumberFormat(locale, { style: 'percent', maximumFractionDigits: digits }).format(share);
}

/** Such as `412 MB`. Counts in thousands, like the offers of hosts. */
export function formatBytes(bytes: number, locale: string): string {
	const [size, unit] = bytes >= 1e9 ? [bytes / 1e9, 'GB'] : [bytes / 1e6, 'MB'];
	return `${new Intl.NumberFormat(locale, { maximumFractionDigits: size < 10 ? 1 : 0 }).format(size)} ${unit}`;
}

/** Whether `next` is a newer version than `now`. Anything strange is not. */
export function isNewer(next: string, now: string): boolean {
	const parse = (text: string) => text.match(/^(\d+)\.(\d+)\.(\d+)$/)?.slice(1).map(Number);
	const [a, b] = [parse(next), parse(now)];
	if (!a || !b) return false;
	const at = a.findIndex((part, i) => part !== b[i]);
	return at >= 0 && a[at] > b[at];
}

/** What stake at a validator earns in one year, for those who delegate to it. See
 * `yearlyPercent` in web/src/lib/stakes.ts. */
export function yearly(dailyRewards: string, activeStake: string, commission: number): number {
	const total = BigInt(activeStake);
	if (total === 0n) return 0;
	return Number((BigInt(dailyRewards) * 365n * BigInt(100 - commission) * 100n) / total) / 10_000;
}

/** When the current period began, even if the election is late because no block came. */
export function hourOf(now: number, staking: { nextPeriod: number; periodSeconds: number }): number {
	const { nextPeriod, periodSeconds } = staking;
	return nextPeriod + Math.floor((now - nextPeriod) / periodSeconds) * periodSeconds;
}

export interface Hour {
	/** Unix seconds. */
	start: number;
	seen: string;
}

/** Sorts the hours of the last week into days of this time zone. */
export function byDay(hours: string, current: number, periodSeconds: number): Hour[][] {
	const days = new Map<string, Hour[]>();
	[...hours].forEach((seen, i) => {
		const start = current - (hours.length - 1 - i) * periodSeconds;
		const date = new Date(start * 1000).toDateString();
		days.set(date, [...(days.get(date) ?? []), { start, seen }]);
	});
	return [...days.values()];
}
