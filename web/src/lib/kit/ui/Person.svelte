<script lang="ts">
	/** Somebody in a list, with the first letter of the name. */
	import type { Snippet } from 'svelte';
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { nameOf, shortAddress } from '#lib/format.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import * as common from '../texts/common.ts';

	interface Props {
		address: string;
		/** Replaces the address below the name. */
		note?: string;
		end?: Snippet;
	}

	let { address, note, end }: Props = $props();

	const name = $derived(address === app.address ? pick(common).name.mine : nameOf(address));
	const known = $derived(address === app.address || !!settings.nameOf(address));
</script>

<div class="person" data-person={address}>
	<span class="letter" aria-hidden="true">{known ? [...name][0].toUpperCase() : '?'}</span>
	<span class="who">
		{name}
		{#if note}
			<span class="small muted note">{note}</span>
		{:else if known}
			<span class="small muted mono note">{shortAddress(address)}</span>
		{/if}
	</span>
	{@render end?.()}
</div>

<style>
	.person {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 52px;
		padding: 5px 0;
	}

	.letter {
		display: flex;
		flex: none;
		align-items: center;
		justify-content: center;
		width: 32px;
		height: 32px;
		border-radius: 50%;
		background: var(--cell);
		font-weight: 700;
	}

	.who {
		flex: 1;
		min-width: 0;
		overflow-wrap: anywhere;
		font-weight: 500;
	}

	.note {
		display: block;
		font-weight: 400;
	}
</style>
