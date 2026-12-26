/** Texts that only the desktop website needs. They are not in `lib/i18n`, or phones would
 * load them too. Every file here has the same two parts. */
import { settings } from '#lib/settings.svelte.ts';

/** The texts of a file in the current language. Call it where the text is shown. */
export const pick = <T>(texts: { en: T; id: T }): T =>
	settings.language === 'en' ? texts.en : texts.id;
