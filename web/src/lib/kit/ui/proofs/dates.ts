/** Times of proofs, such as `4 June 2027, 10:02`. Never `Today`, because these are read
 * long afterwards, and stand in sentences. */
import { formatClock } from '#lib/format.ts';
import { settings } from '#lib/settings.svelte.ts';

export const dayOf = (time: number): string =>
	new Date(time * 1000).toLocaleDateString(settings.language === 'en' ? 'en-GB' : 'id-ID', {
		day: 'numeric',
		month: 'short',
		year: 'numeric'
	});

export const momentOf = (time: number): string => `${dayOf(time)}, ${formatClock(time)}`;
