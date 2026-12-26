<script lang="ts">
	import { abiFor, explainRefusal } from '#lib/abi.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionDetails } from '#lib/node/types.ts';

	/** Why a contract has refused a transaction. */
	let { details }: { details: TransactionDetails | undefined } = $props();
</script>

<section class="card" role="status">
	<p class="error"><b>{t().transaction.failedTitle}</b></p>
	{#if details}
		{#await explainRefusal(details, abiFor(details.to)) then reason}<p>{reason}</p>{/await}
	{/if}
	<p class="muted">{t().transaction.failedText}</p>
</section>

<style>
	b {
		font-weight: 600;
	}
</style>
