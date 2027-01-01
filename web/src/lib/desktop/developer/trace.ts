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
	/** Calls that are not shown, with everything inside of them. */
	left: number;
}

/** A transaction can make thousands of calls. */
export const MOST_FRAMES = 300;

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

const count = (calls: Traced[]): number => calls.reduce((sum, call) => sum + 1 + count(call.calls ?? []), 0);

/** `room` is how many calls can still be shown, and goes down with each. */
async function read(traced: Traced, room: { left: number }): Promise<Frame> {
	const { type: kind, from, to, value, gasUsed, input, error, revertReason } = traced;
	const inKisi = async (hex: string) => (await app.call('readAddress', hex)).address;
	const target = to ? await inKisi(to) : null;
	// In the order in which they happened, and never all at once
	const inner: Frame[] = [];
	const all = traced.calls ?? [];
	for (const call of all) {
		if (room.left <= 0) break;
		room.left--;
		inner.push(await read(call, room));
	}
	const calls = target && input.length >= 10 && !kind.startsWith('CREATE');
	return {
		kind,
		from: await inKisi(from),
		to: target,
		action: calls ? await nameFunction(target, input.slice(2, 10)) : null,
		value: fromUnits(BigInt(value ?? 0)),
		gas: Number(gasUsed),
		error: error && [error, revertReason].filter(Boolean).join(': '),
		calls: inner,
		left: count(all.slice(inner.length))
	};
}

/** Runs a transaction once more on the public node, and tells what happened inside. */
export async function follow(id: string): Promise<Frame> {
	const hash = `0x${id.trim().replace(/^0x/, '')}`;
	const traced = await rpc.ask<Traced>('debug_traceTransaction', hash, { tracer: 'callTracer' });
	return read(traced, { left: MOST_FRAMES });
}
