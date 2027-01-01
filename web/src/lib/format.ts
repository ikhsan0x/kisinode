/** Turns values into text and back. Amounts never become JavaScript numbers. */
import { t } from './i18n/index.svelte';
import type { TokenBalance, TokenView, TransactionView } from './node/types';
import { settings } from './settings.svelte';
import { SYSTEM_NAMES } from './system';

const DECIMALS = 18;

/** Amount such as `1.5` in the smallest unit. Fails if it has more decimals, because the
 * result would be many times larger. */
export function toUnits(amount: string, decimals = DECIMALS): bigint {
	const [whole, fraction = ''] = amount.split('.');
	if (fraction.length > decimals) throw new RangeError('too many decimals');
	return BigInt(whole + fraction.padEnd(decimals, '0'));
}

export function fromUnits(units: bigint, decimals = DECIMALS): string {
	const digits = units.toString().padStart(decimals + 1, '0');
	const split = digits.length - decimals;
	const fraction = digits.slice(split).replace(/0+$/, '');
	return digits.slice(0, split) + (fraction && `.${fraction}`);
}

/** What the validator got per gas on top of the base fee. `null` for a transaction that paid
 * less than the base fee, because check-ins and reports of validators are free. */
export function tipOf(gasPrice: string, baseFee: string): string | null {
	const tip = toUnits(gasPrice) - toUnits(baseFee);
	return tip < 0n ? null : fromUnits(tip);
}

/** Signs that look like the letters of KISI, in most fonts. */
const LOOKALIKES: Record<string, string> = {
	'1': 'I', '|': 'I', '!': 'I', L: 'I', '5': 'S', $: 'S',
	К: 'K', І: 'I', Ӏ: 'I', Ѕ: 'S', Κ: 'K', Ι: 'I', Қ: 'K', Ҝ: 'K', Ҡ: 'K', Ꮶ: 'K', Ꮪ: 'S'
};

/** Whether people could take this name for that of the coin itself. */
export function looksLikeKisi(text: string): boolean {
	// Takes accents off, and turns letters of other sizes and styles into ordinary ones
	const plain = text.normalize('NFKD').toUpperCase();
	const letters = [...plain].map((sign) => LOOKALIKES[sign] ?? sign);
	return letters.join('').replace(/[^\p{L}]/gu, '') === 'KISI';
}

/** How to call a token. It has chosen its symbol itself, so one that calls itself KISI is
 * shown with its address. */
export function symbolOf({ symbol, address }: Pick<TokenView, 'symbol' | 'address'>): string {
	return looksLikeKisi(symbol) ? `${symbol} (token ${shortAddress(address)})` : symbol;
}

/** Such as `25 KOPI`. */
export function formatToken(token: TokenBalance, shown = 4): string {
	const { units, decimals } = token;
	return `${formatAmount(fromUnits(BigInt(units), decimals), shown)} ${symbolOf(token)}`;
}

/** What a transaction has moved: tokens, or else KISI. */
export interface Movement {
	/** Exact. Missing if the transaction only did something in a contract. */
	amount: string | null;
	symbol: string;
	incoming: boolean;
	/** The contract of the token, which alone tells it from others with the same symbol. */
	token?: string;
}

export function movementOf(tx: TransactionView, address: string): Movement {
	const kisi = (amount: string | null, incoming: boolean) => ({ amount, symbol: 'KISI', incoming });
	if (tx.kind === 'withdraw' || tx.kind === 'report') return kisi(tx.returned, true);
	const { dispersed } = tx;
	if (dispersed) {
		const { token, payments } = dispersed;
		const sent = tx.from === address;
		const mine = sent ? payments : payments.filter(([to]) => to === address);
		if (mine.length > 0) {
			const units = mine.reduce((sum, [, amount]) => sum + (token ? BigInt(amount) : toUnits(amount)), 0n);
			const amount = fromUnits(units, token?.decimals);
			return token
				? { amount, symbol: symbolOf(token), incoming: !sent, token: token.address }
				: kisi(amount, !sent);
		}
	}
	const token = tx.tokens.find(({ from, to }) => from === address || to === address);
	// Only the own part of a payment to many
	if (tx.steps.length > 0 && tx.from !== address) {
		const mine = tx.steps.filter(({ to }) => to === address).map(({ value }) => toUnits(value));
		const sum = mine.reduce((sum, units) => sum + units, 0n);
		if (sum > 0n) return kisi(fromUnits(sum), true);
	}
	if (token && tx.value === '0') {
		const amount = fromUnits(BigInt(token.units), token.decimals);
		const incoming = token.from !== address;
		return { amount, symbol: symbolOf(token), incoming, token: token.address };
	}
	const isNothing = tx.kind !== 'transfer' && tx.value === '0';
	return kisi(isNothing ? null : tx.value, tx.from !== address);
}

/** The same for people. The text is empty if nothing was moved. */
export function movedBy(tx: TransactionView, address: string): { text: string; incoming: boolean } {
	const { amount, symbol, incoming } = movementOf(tx, address);
	return { text: amount === null ? '' : `${formatAmount(amount)} ${symbol}`, incoming };
}

/** Groups thousands, and cuts off decimals that nobody reads. Never rounds up. */
export function formatAmount(amount: string, decimals = 4): string {
	const [whole, fraction = ''] = amount.split('.');
	// A tiny amount must not look like nothing
	const least = whole === '0' ? /^0*/.exec(fraction)![0].length + 1 : 0;
	const shown = fraction.slice(0, Math.max(decimals, least)).replace(/0+$/, '');
	return formatInteger(whole) + (shown && settings.stored.decimal + shown);
}

/** Fees and totals are rounded up, so that nobody pays more than was shown. */
export function formatCost(amount: string): string {
	const step = 10n ** BigInt(DECIMALS - 4);
	return formatAmount(fromUnits(((toUnits(amount) + step - 1n) / step) * step));
}

export function formatInteger(value: number | string): string {
	const separator = settings.stored.decimal === ',' ? '.' : ',';
	return String(value).replace(/\B(?=(\d{3})+$)/g, separator);
}

/** For sizes and shares. Leaves out zeros at the end. */
export function formatDecimal(value: number, digits = 1): string {
	return String(Number(value.toFixed(digits))).replace('.', settings.stored.decimal);
}

export function formatPercent(share: number): string {
	return `${Math.round(share * 100)}%`;
}

/** A share of time. Never rounds up, or a missed hour would look like nothing. */
export function formatUptime(share: number | null): string {
	return share === null ? '–' : `${formatDecimal(Math.floor(share * 1000) / 10)}%`;
}

/** What something earns in a year, in percent. Can be in the thousands. */
export function formatYearly(percent: number): string {
	return percent < 100 ? `${formatDecimal(percent)}%` : `${formatInteger(Math.round(percent))}%`;
}

/** A price per gas. In KISI it would be nothing but zeros. */
export function formatGwei(price: string): string {
	return `${formatDecimal(Number(toUnits(price) / 10_000_000n) / 100, 2)} Gwei`;
}

/** Keeps digits and one separator, so that nobody can type nonsense. */
export function cleanAmount(text: string): string {
	const { decimal } = settings.stored;
	const [whole, ...rest] = text.replace(/[.,]/g, decimal).split(decimal);
	const digits = (part: string) => part.replace(/\D/g, '');
	const start = digits(whole).slice(0, 10).replace(/^0+(?=\d)/, '');
	return rest.length ? `${start || '0'}${decimal}${digits(rest.join('')).slice(0, 18)}` : start;
}

/** What the user typed as a plain amount, or `null` if it is not complete. */
export function parseAmount(text: string): string | null {
	const { decimal } = settings.stored;
	const match = /^(\d+)(?:[.,](\d{1,18}))?$/.exec(text.trim());
	if (!match || (match[2] !== undefined && !text.includes(decimal))) return null;
	const whole = match[1].replace(/^0+(?=\d)/, '');
	return match[2] === undefined ? whole : `${whole}.${match[2]}`;
}

export function shortAddress(address: string): string {
	return `${address.slice(0, 8)}…${address.slice(-4)}`;
}

/** New tokens come from address 0, which nobody owns. */
export const isNobody = (address: string) => address === 'kisi1111111111111111111111111114nidxc';

/** Name of a contact, or a short address. */
export function nameOf(address: string): string {
	return settings.nameOf(address) ?? SYSTEM_NAMES[address] ?? shortAddress(address);
}

export function shortId(id: string, start = 8): string {
	return `${id.slice(0, start)}…${id.slice(-4)}`;
}

const locale = () => (settings.language === 'en' ? 'en-GB' : 'id-ID');

export function formatDay(time: number, now: number): string {
	const day = (seconds: number) => new Date(seconds * 1000).toDateString();
	if (day(time) === day(now)) return t().common.today;
	if (day(time) === day(now - 86_400)) return t().common.yesterday;
	const date = new Date(time * 1000);
	const year = date.getFullYear() === new Date(now * 1000).getFullYear() ? undefined : 'numeric';
	return date.toLocaleDateString(locale(), { day: 'numeric', month: 'long', year });
}

export function formatClock(time: number, seconds = false): string {
	const second = seconds ? '2-digit' : undefined;
	const options = { hour: '2-digit', minute: '2-digit', second } as const;
	return new Date(time * 1000).toLocaleTimeString(locale(), options);
}

/** A time in the future, such as `14:30` or `27 December 14:30`. */
export function formatUntil(time: number, now: number): string {
	const today = new Date(time * 1000).toDateString() === new Date(now * 1000).toDateString();
	return today ? formatClock(time) : `${formatDay(time, now)} ${formatClock(time)}`;
}

export function formatDuration(seconds: number): string {
	const { common } = t();
	if (seconds < 60) return common.seconds(Math.max(0, Math.floor(seconds)));
	if (seconds < 3600) return common.minutes(Math.floor(seconds / 60));
	if (seconds < 86_400) return common.hours(Math.floor(seconds / 3600));
	return common.days(Math.floor(seconds / 86_400));
}

export function formatAgo(time: number, now: number): string {
	return now - time < 1 ? t().common.now : t().common.ago(formatDuration(now - time));
}

/** `kisi:kisiHBMN...?amount=1.5`, as in the QR codes of this app. */
export function paymentLink(address: string, amount: string | null): string {
	return amount ? `kisi:${address}?amount=${amount}` : address;
}

export function parsePaymentLink(text: string): { address: string; amount?: string } {
	const match = /^kisi:([a-z0-9]+)(?:\?amount=(\d+(?:\.\d{1,18})?))?$/i.exec(text.trim());
	return match ? { address: match[1], amount: match[2] } : { address: text.trim() };
}

/** Shows characters that nobody sees, or that turn a text around, so that what somebody reads
 * is what they sign. Joined pictures stay as they are. */
export const visible = (text: string): string =>
	text.replace(/[\p{Cf}\p{Zl}\p{Zp}]/gu, (c, at: number, all: string) => {
		const before = all.slice(Math.max(0, at - 6), at);
		if (c === '\u200d' && /\p{Extended_Pictographic}[\ufe0f\u{1f3fb}-\u{1f3ff}]*$/u.test(before)) return c;
		const code = c.codePointAt(0)!.toString(16);
		return code.length > 4 ? `\\u{${code}}` : `\\u${code.padStart(4, '0')}`;
	});
