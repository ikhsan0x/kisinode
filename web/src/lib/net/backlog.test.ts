import { describe, expect, test } from 'bun:test';
import { Backlog, Receipts } from './backlog';

describe('what waits for the worker', () => {
	test('has an end for every peer', () => {
		const backlog = new Backlog();
		let sent = 0;
		while (backlog.add(1, 10)) sent += 1;
		expect(sent).toBe(1_000);
		// Others are not held up
		expect(backlog.add(2, 10)).toBe(true);
		sent = 0;
		while (backlog.add(3, 250_000)) sent += 1;
		expect(sent).toBe(48);
	});

	test('does not count anymore once it is handled', () => {
		const [backlog, receipts] = [new Backlog(), new Receipts()];
		for (let n = 0; n < 5_000; n += 1) {
			expect(backlog.add(1, 200_000)).toBe(true);
			if (receipts.add(1, 200_000) || n % 17 === 16) backlog.handled(receipts.take());
		}
		expect(receipts.take()).toHaveLength(1);
		expect(receipts.take()).toEqual([]);
		// Somebody who has left meanwhile
		backlog.forget(1);
		backlog.handled([[1, 5, 5]]);
		expect(backlog.add(1, 1)).toBe(true);
	});

	test('is told in time even if no timer gets a turn', () => {
		const [backlog, receipts] = [new Backlog(), new Receipts()];
		let told = 0;
		for (let n = 0; n < 3_000; n += 1) {
			backlog.add(1, 10);
			if (!receipts.add(1, 10)) continue;
			backlog.handled(receipts.take());
			told += 1;
		}
		expect(told).toBe(15);
		expect(backlog.add(1, 10)).toBe(true);
	});
});
