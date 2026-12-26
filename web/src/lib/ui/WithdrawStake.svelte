<script lang="ts">
	/** Takes stake back from one validator. */
	import { cleanAmount, formatAmount, nameOf, parseAmount, toUnits } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { StakeRequest } from '#lib/node/types.ts';
	import Fact from './Fact.svelte';
	import StakeDialog from './StakeDialog.svelte';

	interface Props {
		validator: string;
		/** Everything that the user has there. */
		amount: string;
		waitDays: number;
		onclose: () => void;
	}

	let { validator, amount, waitDays, onclose }: Props = $props();

	let typed = $state('');
	const part = $derived(parseAmount(typed));
	const tooMuch = $derived(part !== null && toUnits(part) > toUnits(amount));
	const request = $derived<StakeRequest>({ undelegate: [validator, tooMuch ? null : part] });
</script>

<StakeDialog title={t().stake.withdrawTitle} submit={t().stake.withdraw} {request} {onclose}>
	{#snippet facts()}
		<Fact label={t().stake.validator}>{nameOf(validator)}</Fact>
		<Fact label={t().send.amount}>
			{part === null || tooMuch
				? `${t().common.all}, ${formatAmount(amount)} KISI`
				: `${formatAmount(part, 18)} KISI`}
		</Fact>
	{/snippet}
	<div>
		<label class="label" for="part">{t().stake.howMuch}</label>
		<input
			id="part"
			class="field"
			inputmode="decimal"
			autocomplete="off"
			placeholder={formatAmount(amount)}
			value={typed}
			oninput={(event) => {
				typed = cleanAmount(event.currentTarget.value);
				event.currentTarget.value = typed;
			}}
		/>
	</div>
	<p class="small muted">{t().stake.wait(waitDays)}</p>
</StakeDialog>
