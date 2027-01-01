/** Puts values into the places `{0}`, `{1}` and so on of a text. */
export const fill = (text: string, ...values: (string | number | bigint)[]): string =>
	text.replace(/\{(\d)\}/g, (place, number) => String(values[Number(number)] ?? place));
