import { describe, expect, test } from 'bun:test';
import { hashTypedData } from 'viem';
import { Refused } from './sessionTargets';
import { signedTypedData } from './typedData';

const typed = () => ({
	domain: { name: 'Game', version: '2', chainId: 5474, verifyingContract: `0x${'11'.repeat(20)}` },
	types: {
		Item: [{ name: 'id', type: 'uint256' }],
		Order: [
			{ name: 'items', type: 'Item[]' },
			{ name: 'note', type: 'string' }
		]
	} as Record<string, { name: string; type: string }[]>,
	primaryType: 'Order',
	message: { items: [{ id: '1' }], note: 'hi' } as Record<string, unknown>
});

describe('typed data', () => {
	test('shows the type, the domain and the message that are signed', () => {
		const data = typed();
		const signed = signedTypedData(data);
		expect(signed.type).toBe('Order');
		expect(signed.domain).toEqual(data.domain);
		expect(signed.message).toEqual(data.message);
		expect(signed.hash).toBe(hashTypedData(data as any));
	});

	test('is refused if the screen would show more than is signed', () => {
		const more = typed();
		more.message.amount = '1';
		expect(() => signedTypedData(more)).toThrow('amount');
		const inside = typed();
		inside.message.items = [{ id: '1', price: '0' }];
		expect(() => signedTypedData(inside)).toThrow('price');
		const domain: any = typed();
		domain.domain.other = 'x';
		expect(() => signedTypedData(domain)).toThrow('other');
		// A website can name the fields of the domain itself, and leave one out
		const short: any = typed();
		short.types.EIP712Domain = [{ name: 'name', type: 'string' }];
		expect(() => signedTypedData(short)).toThrow('version');
	});

	test('is refused if a field is missing', () => {
		const data = typed();
		delete data.message.note;
		expect(() => signedTypedData(data)).toThrow(Refused);
		// With the domain as the message, nothing but the type would be wrong
		const domain = { ...typed(), primaryType: 'EIP712Domain', message: typed().domain };
		expect(() => signedTypedData(domain)).toThrow(Refused);
		expect(() => signedTypedData({ ...typed(), primaryType: 'toString' })).toThrow(Refused);
	});
});
