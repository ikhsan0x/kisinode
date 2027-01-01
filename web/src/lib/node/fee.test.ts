import { expect, test } from 'bun:test';
import { compareFee } from './fee';

test('nothing is signed that costs far more than the user has seen', () => {
	for (const now of ['0', '0.9', '1', '1.49']) expect(() => compareFee(now, '1')).not.toThrow();
	for (const now of ['1.51', '200']) expect(() => compareFee(now, '1')).toThrow('fee_risen');
	// Free, and then it is not anymore
	expect(() => compareFee('0.01', '0')).toThrow('fee_risen');
	// Nobody has seen a fee
	expect(() => compareFee('5')).not.toThrow();
});
