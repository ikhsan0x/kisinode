import { expect, test } from 'bun:test';
import { household } from '../../worker/household';

test('addresses of one customer count as one', () => {
	const same = ['2001:db8:0:1::1', '2001:0db8:0000:0001:ffff::', '2001:DB8:0:1:2:3:4:5', '2001:db8:0:1::'];
	for (const ip of same) expect(household(ip)).toBe('2001:db8:0:1::/64');
	expect(household('2001:db8::1')).toBe('2001:db8:0:0::/64');
	expect(household('2001:db8:0:2::1')).not.toBe(household(same[0]));
	expect(household('::1')).toBe('0:0:0:0::/64');
	expect(household('::ffff:203.0.113.7')).toBe('203.0.113.7');
	expect(household('203.0.113.7')).toBe('203.0.113.7');
	expect(household(null)).toBe('unknown');
});
