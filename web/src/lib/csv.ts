/** Tables as files that every spreadsheet can open (RFC 4180). */

/** Spreadsheets run a text that starts like a formula, and strangers choose the names of
 * tokens. A plain number is harmless, and has to stay one. */
function escaped(text: string): string {
	const isNumber = /^-?\d+(\.\d+)?$/.test(text);
	const safe = !isNumber && /^([\t\r]|\s*[=+\-@＝＋－＠])/.test(text) ? `'${text}` : text;
	return /[",;\r\n\t]/.test(safe) ? `"${safe.replaceAll('"', '""')}"` : safe;
}

/** The first row has the titles. */
export function toCsv(rows: string[][]): string {
	return rows.map((row) => `${row.map(escaped).join(',')}\r\n`).join('');
}

export function saveCsv(name: string, rows: string[][]): void {
	const link = document.createElement('a');
	// Without the mark at the start, Excel would not read it as UTF-8
	link.href = URL.createObjectURL(new Blob(['\ufeff', toCsv(rows)], { type: 'text/csv' }));
	link.download = `${name}.csv`;
	link.click();
	URL.revokeObjectURL(link.href);
}
