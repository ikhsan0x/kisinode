<script lang="ts">
	/** After something was proposed: who still has to agree, and the link for them. */
	import { pick } from '#lib/desktop/texts/index.ts';
	import type { SharedWallet } from '#lib/kit/shared.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import * as texts from '#lib/kit/texts/shared.ts';
	import ShareButtons from '#lib/ui/ShareButtons.svelte';
	import { here } from '#lib/view.ts';
	import Result from '../Result.svelte';

	let { wallet, id, title, until }: { wallet: SharedWallet; id: bigint; title: string; until: string } = $props();

	const text = $derived(pick(texts));
	const missing = $derived(wallet.threshold - 1);
	const path = $derived(`${here('/shared/proposal')}?w=${wallet.address}&id=${id}`);
	const link = $derived(new URL(path, location.origin).href);
</script>

{#snippet actions()}
	<p class="link mono">{link}</p>
	<ShareButtons text={link} />
{/snippet}

<Result kind="good" {title} {actions}>
	<p>{missing > 0 ? fill(text.propose.doneText, missing, until) : text.proposal.readyAlready}</p>
</Result>
<a class="button quiet fit" href={path}>{text.propose.see}</a>

<style>
	.link {
		padding: 12px 14px;
		border-radius: 12px;
		background: var(--ground);
		overflow-wrap: anywhere;
	}

	:global(.desktop) .button {
		align-self: flex-start;
	}
</style>
