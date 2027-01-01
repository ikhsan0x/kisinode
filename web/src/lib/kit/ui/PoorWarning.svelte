<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { formatAmount, formatCost } from '#lib/format.ts';
	import EmptyWallet from '#lib/ui/EmptyWallet.svelte';
	import type { Poor } from '../check.ts';
	import * as common from '../texts/common.ts';
	import { fill } from '../texts/fill.ts';
	import * as tokens from '../texts/tokens.ts';
	import Warning from './Warning.svelte';

	let { poor }: { poor: Poor } = $props();
</script>

<div class="stack" role="alert">
	<Warning title={pick(tokens).create.failed}>
		<p>{fill(pick(common).fail.needMore, formatCost(poor.need), formatAmount(poor.have))}</p>
	</Warning>
	{#if app.faucet}<EmptyWallet />{/if}
</div>
