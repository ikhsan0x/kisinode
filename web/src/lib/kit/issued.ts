/** The proofs that this device has issued. Only here are their secrets, so they are saved
 * before anything is sent. */
import type { Hex } from 'viem';
import { app } from '../app.svelte';
import { settings, type IssuedProof } from '../settings.svelte';
import { contentOf } from './proofs';
import type { Claim } from './proofLink';

/** Those of this network and this wallet. */
export const issuedHere = (issuer: Hex): IssuedProof[] =>
	settings.stored.proofs.filter(
		({ network, claim }) => network === app.status?.network && claim.issuer === issuer
	);

/** `false` if this device has no room for them, and then nothing may be sent. */
export function keepIssued(claims: Claim[], expires: number): boolean {
	const network = app.status!.network;
	const issued = Math.floor(Date.now() / 1000);
	const added = claims.map((claim) => ({ network, claim, content: contentOf(claim), issued, expires }));
	const others = settings.stored.proofs.filter(({ content }) => !added.some((one) => one.content === content));
	const before = settings.stored.proofs;
	if (settings.set({ proofs: [...others, ...added] })) return true;
	settings.set({ proofs: before });
	return false;
}

export function forgetIssued(content: Hex): void {
	settings.set({ proofs: settings.stored.proofs.filter((proof) => proof.content !== content) });
}
