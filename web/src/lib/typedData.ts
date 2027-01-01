/** Typed data (EIP-712) of a website, cut down to what a signature of it really covers. */
import { getTypesForEIP712Domain, hashTypedData, type Hex } from 'viem';
import { Refused } from './sessionTargets';

export interface Signed {
	/** What kind of thing the message is. */
	type: string;
	domain: Record<string, unknown>;
	message: unknown;
	hash: Hex;
}

type Types = Record<string, { name: string; type: string }[]>;

/** `value` as its type names it. Fails if it has more or less than that, because the
 * screen would then show something else than is signed. */
function signed(types: Types, type: string, value: unknown): unknown {
	const array = /^(.*)\[[0-9]*\]$/.exec(type);
	if (array) {
		if (!Array.isArray(value)) throw new Refused(`${type} needs a list`);
		return value.map((item) => signed(types, array[1], item));
	}
	const isObject = typeof value === 'object' && value !== null;
	if (!Object.hasOwn(types, type)) {
		if (value === undefined || value === null || isObject) throw new Refused(`${type} needs a value`);
		return value;
	}
	if (!isObject || Array.isArray(value)) throw new Refused(`${type} needs fields`);
	const fields = types[type];
	const unnamed = Object.keys(value).filter((key) => !fields.some(({ name }) => name === key));
	if (unnamed.length > 0) throw new Refused(`${type} has no field named ${unnamed.join(', ')}`);
	const own = value as Record<string, unknown>;
	return Object.fromEntries(
		fields.map(({ name, type }) => [name, signed(types, type, Object.hasOwn(own, name) ? own[name] : undefined)])
	);
}

/** Fails if the message or the domain hold something that would not be signed. */
export function signedTypedData(typed: any): Signed {
	const entries = Object.entries(typed.domain ?? {});
	const domain = Object.fromEntries(entries.filter(([, value]) => value !== null && value !== undefined));
	const types: Types = { EIP712Domain: getTypesForEIP712Domain({ domain }), ...typed.types };
	const type = typed.primaryType;
	if (typeof type !== 'string' || type === 'EIP712Domain' || !Object.hasOwn(types, type)) {
		throw new Refused('there is no such primary type');
	}
	return {
		type,
		domain: signed(types, 'EIP712Domain', domain) as Record<string, unknown>,
		message: signed(types, type, typed.message),
		hash: hashTypedData({ ...typed, domain })
	};
}
