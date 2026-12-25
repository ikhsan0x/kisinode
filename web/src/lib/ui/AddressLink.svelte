<script lang="ts">
	import { resolve } from '$app/paths';
	import { nameOf } from '#lib/format.ts';
	import CopyButton from './CopyButton.svelte';

	/** The name of a contact or a short address, which leads to its page. */
	let { address, copy = false }: { address: string; copy?: boolean } = $props();
	const name = $derived(nameOf(address));
</script>

<a class={{ mono: name.includes('…') }} href="{resolve('/app/address')}?a={address}">{name}</a>
{#if copy}<CopyButton text={address} label={name} bare />{/if}

<style>
	a {
		position: relative;
		color: var(--accent);
		text-decoration: none;
	}

	a:hover {
		text-decoration: underline;
	}

	a + :global(button) {
		margin-left: 6px;
		vertical-align: middle;
	}
</style>
