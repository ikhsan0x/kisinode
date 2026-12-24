<script lang="ts">
	import type { Snippet } from 'svelte';
	import Icon from './Icon.svelte';
	import type { IconName } from './icons';

	let { icon = 'info', children }: { icon?: IconName; children: Snippet } = $props();
</script>

<p class="muted">
	<Icon name={icon} size={18} />
	<span>{@render children()}</span>
</p>

<style>
	p {
		display: flex;
		gap: 10px;
		font-size: 14px;
	}
</style>
