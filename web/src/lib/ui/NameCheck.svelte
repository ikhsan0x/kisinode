<script lang="ts">
	/** Says it clearly if a name leads elsewhere than the last time, and waits until the
	 * user has seen both addresses. */
	import { t } from '#lib/i18n/index.svelte.ts';
	import { changedNames } from '#lib/nameService.ts';
	import AddressText from './AddressText.svelte';

	interface Props {
		payments: { name?: string; address: string }[];
		/** Whether these payments may be signed. */
		ok: boolean;
	}

	let { payments, ok = $bindable() }: Props = $props();

	const changed = $derived(changedNames(payments));
	let confirmed = $state(false);
	$effect(() => {
		ok = changed.length === 0 || confirmed;
	});
</script>

{#if changed.length > 0}
	<div class="changed" role="alert">
		{#each changed as { name, before, address } (name)}
			<p class="error"><b>{t().names.changedTitle(name)}</b></p>
			<p class="small">{t().names.changed(name)}</p>
			<p class="small muted">{t().names.before}</p>
			<AddressText address={before} />
			<p class="small muted">{t().names.now}</p>
			<AddressText {address} />
		{/each}
		<label>
			<input type="checkbox" bind:checked={confirmed} />
			<span>{t().names.confirmChanged}</span>
		</label>
	</div>
{/if}

<style>
	.changed {
		display: flex;
		flex-direction: column;
		gap: 4px;
		padding: 12px 14px;
		border: 1px solid var(--red);
		border-radius: 12px;
	}

	label {
		display: flex;
		align-items: center;
		gap: 10px;
		margin-top: 8px;
		font-weight: 500;
	}
</style>
