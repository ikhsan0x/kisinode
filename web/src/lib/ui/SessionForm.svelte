<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { cleanAmount, parseAmount, toUnits } from '#lib/format.ts';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import type { Permissions } from '#lib/node/types.ts';
	import { LENGTHS } from '#lib/sessions.svelte.ts';
	import Choice from './Choice.svelte';

	/** Asks what a new session may do. */
	interface Props {
		submit: string;
		/** Gets what the user is about to sign, and its fee. */
		onreview: (permissions: Permissions, fee: string) => void;
	}

	let { submit, onreview }: Props = $props();

	let length = $state<keyof typeof LENGTHS>('hour');
	let typed = $state('10');
	let failure = $state('');

	const amount = $derived(parseAmount(typed));
	const ready = $derived(amount !== null && toUnits(amount) > 0n);

	async function review(event: SubmitEvent) {
		event.preventDefault();
		if (amount === null) return;
		failure = '';
		const permissions: Permissions = {
			expires: Math.floor(Date.now() / 1000) + LENGTHS[length],
			limit: amount,
			payments: true,
			targets: []
		};
		try {
			onreview(permissions, await app.call('quoteSession', permissions));
		} catch (error) {
			failure = explain((error as Error).message);
		}
	}
</script>

<form class="stack" onsubmit={review}>
	<div class="stack-small">
		<span class="label">{t().sessions.length}</span>
		<Choice
			label={t().sessions.length}
			value={length}
			onchange={(value) => (length = value)}
			options={[
				{ value: 'hour', label: t().sessions.hour },
				{ value: 'day', label: t().sessions.day },
				{ value: 'week', label: t().sessions.week }
			]}
		/>
	</div>
	<div>
		<label class="label" for="limit">{t().sessions.limit}</label>
		<input
			id="limit"
			class="field"
			inputmode="decimal"
			autocomplete="off"
			value={typed}
			oninput={(event) => {
				typed = cleanAmount(event.currentTarget.value);
				event.currentTarget.value = typed;
			}}
		/>
		<p class="small muted">{t().sessions.limitNote}</p>
	</div>
	{#if failure}<p class="error" role="alert">{failure}</p>{/if}
	<button class="button" disabled={!ready}>{submit}</button>
</form>

<style>
	.stack-small {
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
</style>
