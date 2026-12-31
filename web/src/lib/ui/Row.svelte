<script lang="ts">
	import type { Snippet } from 'svelte';
	import Icon from './Icon.svelte';
	import type { IconName } from './icons';

	interface Props {
		label: string;
		icon?: IconName;
		note?: string;
		value?: string;
		href?: string;
		onclick?: () => void;
		/** For links that would otherwise leave the wallet, and stop its node. */
		newTab?: boolean;
		/** Replaces the value and the arrow. */
		end?: Snippet;
	}

	let { label, icon, note, value, href, onclick, newTab, end }: Props = $props();
	const external = $derived(newTab || href?.startsWith('http'));
</script>

{#snippet content()}
	{#if icon}<span class="muted icon"><Icon name={icon} /></span>{/if}
	<span class="label-text">
		{label}
		{#if note}<span class="small muted note">{note}</span>{/if}
	</span>
	{#if end}
		{@render end()}
	{:else}
		{#if value}<span class="muted">{value}</span>{/if}
		{#if href || onclick}<span class="muted icon"><Icon name="next" size={18} /></span>{/if}
	{/if}
{/snippet}

{#if href}
	<a
		class="row"
		{href}
		target={external ? '_blank' : undefined}
		rel={external ? 'noreferrer' : undefined}>{@render content()}</a
	>
{:else if onclick}
	<button class="row" type="button" {onclick}>{@render content()}</button>
{:else}
	<div class="row">{@render content()}</div>
{/if}

<style>
	.row {
		display: flex;
		align-items: center;
		gap: 12px;
		width: 100%;
		min-height: 46px;
		padding: 5px 0;
		color: var(--text);
		text-align: left;
		text-decoration: none;
	}

	.icon {
		display: flex;
	}

	.label-text {
		flex: 1;
		min-width: 0;
		font-weight: 500;
	}

	.note {
		display: block;
		font-weight: 400;
	}
</style>
