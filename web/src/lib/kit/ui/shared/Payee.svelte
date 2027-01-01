<script lang="ts">
	/** Somebody with the whole address, to compare before signing. */
	import type { Snippet } from 'svelte';
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { nameOf } from '#lib/format.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import AddressText from '#lib/ui/AddressText.svelte';

	let { address, name, end }: { address: string; name?: string; end?: Snippet } = $props();

	const called = $derived(
		address === app.address
			? pick(common).name.mine
			: (name ?? (settings.nameOf(address) ? nameOf(address) : undefined))
	);
</script>

<div class="payee">
	{#if called || end}<p><b>{called}</b>{@render end?.()}</p>{/if}
	<AddressText {address} />
</div>

<style>
	.payee {
		padding: 10px 0;
	}

	p {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
	}

	b {
		overflow-wrap: anywhere;
		font-weight: 600;
	}
</style>
