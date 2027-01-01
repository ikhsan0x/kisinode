<script lang="ts">
	/** Something that cannot be undone, or that could cost everything. With `agree`, nobody
	 * goes on without a tick. */
	import type { Snippet } from 'svelte';

	interface Props {
		title: string;
		/** Text next to the box that has to be ticked. */
		agree?: string;
		agreed?: boolean;
		children: Snippet;
	}

	let { title, agree, agreed = $bindable(false), children }: Props = $props();
</script>

<div class="warning">
	<strong>{title}</strong>
	{@render children()}
	{#if agree}
		<label><input type="checkbox" bind:checked={agreed} /><span>{agree}</span></label>
	{/if}
</div>

<style>
	.warning {
		display: grid;
		gap: 6px;
		padding: 12px 14px;
		border: 1px solid var(--red);
		border-radius: 12px;
		font-size: 14px;
	}

	strong {
		color: var(--red);
	}

	label {
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 44px;
	}

	input {
		flex: none;
		width: 22px;
		height: 22px;
		accent-color: var(--accent);
	}
</style>
