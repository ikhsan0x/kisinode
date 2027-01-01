<script lang="ts">
	/** A link with its secret, as a QR code and as text. */
	import { pick } from '#lib/desktop/texts/index.ts';
	import { linkOf, type Claim } from '#lib/kit/proofLink.ts';
	import * as texts from '#lib/kit/texts/proofs.ts';
	import ShareButtons from '#lib/ui/ShareButtons.svelte';
	import ProofCode from './ProofCode.svelte';
	import { publicPage } from './publicPage.ts';

	let { claim }: { claim: Claim } = $props();

	const link = $derived(linkOf(claim, publicPage()));
</script>

<ProofCode {link} caption={claim.topic} />
<p class="link mono" data-testid="proof-link">{link}</p>
<ShareButtons text={link} />
<p class="small muted">{pick(texts).one.warnShare}</p>

<style>
	.link {
		overflow: auto;
		max-height: 9em;
		padding: 12px 14px;
		border-radius: 12px;
		background: var(--ground);
		overflow-wrap: anywhere;
	}
</style>
