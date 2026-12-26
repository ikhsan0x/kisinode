import { describe, expect, test } from 'bun:test';
import { toCsv } from './csv.ts';

/** One cell, without the end of its line. */
const cell = (text: string) => toCsv([[text]]).slice(0, -2);

describe('toCsv', () => {
	test('separates cells with commas and ends every line', () => {
		expect(toCsv([['a', 'b'], ['c', '']])).toBe('a,b\r\nc,\r\n');
	});

	test('quotes separators, quotes and line breaks', () => {
		expect(cell('1,5')).toBe('"1,5"');
		expect(cell('a;b')).toBe('"a;b"');
		expect(cell('the "one"')).toBe('"the ""one"""');
		expect(cell('two\nlines')).toBe('"two\nlines"');
		expect(cell('two\r\nlines')).toBe('"two\r\nlines"');
	});

	test('keeps texts from running as formulas', () => {
		expect(cell('=1+1')).toBe("'=1+1");
		expect(cell('+cmd')).toBe("'+cmd");
		expect(cell('-cmd')).toBe("'-cmd");
		expect(cell('@SUM(A1)')).toBe("'@SUM(A1)");
		expect(cell('  =1+1')).toBe("'  =1+1");
		expect(cell('＝1+1')).toBe("'＝1+1");
		expect(cell('\ttext')).toBe('"\'\ttext"');
		expect(cell('\rtext')).toBe('"\'\rtext"');
		expect(cell('=HYPERLINK("x","y")')).toBe('"\'=HYPERLINK(""x"",""y"")"');
	});

	test('leaves a negative number a number', () => {
		expect(cell('-12.5')).toBe('-12.5');
		expect(cell('-3')).toBe('-3');
	});

	test('gives nothing for an empty table', () => {
		expect(toCsv([])).toBe('');
	});
});
