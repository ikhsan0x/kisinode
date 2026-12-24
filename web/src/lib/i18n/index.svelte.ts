import { settings } from '../settings.svelte';
import { en } from './en';
import { id, type Messages } from './id';

/** Texts in the current language. Call it where the text is shown. */
export function t(): Messages {
	return settings.language === 'en' ? en : id;
}

/** Explains an error code from the worker, such as `unknown_word:3`. */
export function explain(code: string): string {
	const [name, detail] = code.split(':');
	const texts = t().errors as Record<string, string | ((n: number) => string) | undefined>;
	const text = texts[name] ?? t().errors.unexpected;
	return typeof text === 'function' ? text(Number(detail)) : text;
}
