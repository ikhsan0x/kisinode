<script lang="ts">
	import type { Snippet } from 'svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import type { IconName } from '#lib/ui/icons.ts';

	/** One thing in a panel that can be changed, with the button or switch for it. */
	interface Props {
		icon: IconName;
		title: string;
		note?: string;
		children: Snippet;
	}

	let { icon, title, note, children }: Props = $props();
</script>

<div class="line">
	<span class="muted icon"><Icon name={icon} size={18} width={1.8} /></span>
	<span class="about">
		{title}
		{#if note}<span class="muted note">{note}</span>{/if}
	</span>
	{@render children()}
</div>

<style>
	.line {
		display: flex;
		align-items: center;
		gap: 14px;
		min-height: 59px;
		padding: 8px 0;
	}

	.line + :global(.line) {
		border-top: 1px solid var(--line);
	}

	.icon {
		display: flex;
	}

	.about {
		flex: 1;
		min-width: 0;
		font-weight: 500;
	}

	.note {
		display: block;
		font-size: 13.5px;
		font-weight: 400;
	}
</style>
