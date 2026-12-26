import { nameFunction } from '#lib/abi.ts';
import { app } from '#lib/app.svelte.ts';
import { fromUnits } from '#lib/format.ts';
import { rpc } from '#lib/rpc.ts';

/** One call, and everything that it has called itself. */
export interface Frame {
	/** Such as `CALL` or `STATICCALL`. */
	kind: string;
	from: string;
	/** `null` if a contract could not be made. */
	to: string | null;
	/** Name of the function, or its selector. `null` if there is none. */
	action: string | null;
	/** In KISI. */
	value: string;
	gas: number;
	error?: string;
	calls: Frame[];
}

/** An answer of `callTracer`. */
interface Traced {
	type: string;
	from: string;
	to?: string | null;
	value?: string;
	gasUsed: string;
	input: string;
	error?: string;
	revertReason?: string;
	calls?: Traced[];
}

async function read(traced: Traced): Promise<Frame> {
	const { type: kind, from, to, value, gasUsed, input, error, revertReason } = traced;
	const inKisi = async (hex: string) => (await app.call('readAddress', hex)).address;
	const target = to ? await inKisi(to) : null;
	const calls = target && input.length >= 10 && !kind.startsWith('CREATE');
	return {
		kind,
		from: await inKisi(from),
		to: target,
		action: calls ? await nameFunction(target, input.slice(2, 10)) : null,
		value: fromUnits(BigInt(value ?? 0)),
		gas: Number(gasUsed),
		error: error && [error, revertReason].filter(Boolean).join(': '),
		calls: await Promise.all((traced.calls ?? []).map(read))
	};
}

/** Runs a transaction once more on the public node, and tells what happened inside. */
export async function follow(id: string): Promise<Frame> {
	const hash = `0x${id.trim().replace(/^0x/, '')}`;
	return read(await rpc.ask<Traced>('debug_traceTransaction', hash, { tracer: 'callTracer' }));
}
