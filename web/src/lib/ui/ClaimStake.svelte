<script lang="ts">
	import { formatAmount } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import StakeDialog from './StakeDialog.svelte';

	/** `amount` is everything that has waited long enough. Nobody can claim only a part. */
	let { amount, onclose }: { amount: string; onclose: () => void } = $props();
</script>

<StakeDialog
	title={t().stake.claim(formatAmount(amount))}
	submit={t().stake.claimNow}
	request="withdraw"
	{onclose}
/>
