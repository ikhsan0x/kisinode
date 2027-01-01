<script lang="ts">
	/** The way of a transaction into its block, as a card. */
	import { pick } from '#lib/desktop/texts/index.ts';
	import { findTransaction } from '#lib/explorer.svelte.ts';
	import TransactionFailure from '#lib/ui/details/TransactionFailure.svelte';
	import TransactionProgress from '#lib/ui/details/TransactionProgress.svelte';
	import * as common from '../texts/common.ts';

	interface Props {
		id: string;
		/** Runs once, when it is in a block. */
		onincluded?: (failed: boolean) => void;
	}

	let { id, onincluded }: Props = $props();

	const found = findTransaction(() => id);
	let told = false;
	$effect(() => {
		if (told || found.tx === undefined || (found.tx && found.tx.height === null)) return;
		told = true;
		// Gone, because another one of this wallet came first
		onincluded?.(found.tx?.failed ?? true);
	});
</script>

{#if found.tx === null}<p class="error" role="alert">{pick(common).fail.lost}</p>{/if}
{#if found.tx?.failed}
	<TransactionFailure details={found.details} />
	<p class="muted">{pick(common).fail.nothing}</p>
{/if}
{#if found.tx}<section class="card stack"><TransactionProgress tx={found.tx} /></section>{/if}
