/** Tries a call before the review opens. */
import { app } from '../app.svelte';
import { tryOut } from '../contracts';
import { toUnits } from '../format';
import type { Call } from '../node/types';
import type { Abi } from 'viem';

export interface Poor {
	/** The fee, in KISI. */
	need: string;
	have: string;
}

/** `null` if there is enough KISI for the fee. Fails with why the contract refuses. */
export async function feeProblem(calls: Call[], abi: Abi): Promise<Poor | null> {
	const { fee, session } = await tryOut(calls, abi);
	const need = session?.fee ?? fee;
	const have = app.status?.available ?? '0';
	return toUnits(need) > toUnits(have) ? { need, have } : null;
}
