/** Where pages of the documentation are. Every page exists in both languages. */
import type { SettingsLanguage } from '../settings.svelte';

export const docsPath = (language: SettingsLanguage, slug = ''): string =>
	`${language === 'id' ? '/id' : ''}/docs${slug && `/${slug}`}`;
