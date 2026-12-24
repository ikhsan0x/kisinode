<script lang="ts">
	import type { Snippet } from 'svelte';

	let { label, children }: { label: string; children: Snippet } = $props();
</script>

<div class="numeric">
	<span class="muted">{label}</span>
	<span class="value">{@render children()}</span>
</div>

<style>
	div {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
		min-height: 42px;
	}

	.value {
		min-width: 0;
		overflow-wrap: anywhere;
		font-weight: 500;
		text-align: right;
	}
</style>
