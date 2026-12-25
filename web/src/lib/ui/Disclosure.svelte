<script lang="ts">
	import type { Snippet } from 'svelte';

	interface Props {
		label: string;
		/** Only one of those with the same name is open at a time. */
		name?: string;
		children: Snippet;
	}

	let { label, name, children }: Props = $props();
</script>

<details {name}>
	<summary>{label}</summary>
	<div>{@render children()}</div>
</details>

<style>
	summary {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		min-height: 48px;
		font-weight: 500;
		cursor: pointer;
	}

	summary::marker {
		content: '';
	}

	summary::after {
		content: '+';
		color: var(--muted);
		font-size: 20px;
		font-weight: 400;
	}

	[open] summary::after {
		content: '−';
	}

	div {
		padding: 0 0 14px;
		font-size: 14px;
	}
</style>
