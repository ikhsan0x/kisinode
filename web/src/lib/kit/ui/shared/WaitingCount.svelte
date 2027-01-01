<script lang="ts">
	/** How many proposals wait for the user, for the menu. */
	import { pick } from '#lib/desktop/texts/index.ts';
	import { ownWallets } from '#lib/kit/own.svelte.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import * as texts from '#lib/kit/texts/shared.ts';

	const own = ownWallets();
	const count = $derived((own.value ?? []).filter(({ known }) => known).reduce((sum, { waiting }) => sum + waiting.length, 0));
</script>

{#if count > 0}<b class="numeric" aria-label={fill(pick(texts).list.waitsYou, count)}>{count}</b>{/if}

<style>
	b {
		min-width: 22px;
		margin-left: auto;
		padding: 1px 6px;
		border-radius: 7px;
		background: var(--fill);
		color: var(--on-fill);
		font-size: 13px;
		text-align: center;
	}
</style>
