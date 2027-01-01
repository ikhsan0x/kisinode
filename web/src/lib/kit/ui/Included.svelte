<script lang="ts">
	/** The way of a transaction into its block, as a card. */
	import { findTransaction } from '#lib/explorer.svelte.ts';
	import TransactionFailure from '#lib/ui/details/TransactionFailure.svelte';
	import TransactionProgress from '#lib/ui/details/TransactionProgress.svelte';

	interface Props {
		id: string;
		/** Runs once, when it is in a block. */
		onincluded?: (failed: boolean) => void;
	}

	let { id, onincluded }: Props = $props();

	const found = findTransaction(() => id);
	let told = false;
	$effect(() => {
		if (told || !found.tx || found.tx.height === null) return;
		told = true;
		onincluded?.(found.tx.failed);
	});
</script>

{#if found.tx?.failed}<TransactionFailure details={found.details} />{/if}
{#if found.tx}<section class="card stack"><TransactionProgress tx={found.tx} /></section>{/if}
