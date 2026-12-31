<script lang="ts">
	import { node } from './api.svelte';
	import Command from './Command.svelte';
	import { isNewer } from './format';
	import { t } from './texts.svelte';
	import type { State } from './types';

	let { state }: { state: State } = $props();

	const newest = $derived(node.newest && isNewer(node.newest, state.version) ? node.newest : null);
</script>

{#if newest || state.node.outdated}
	<div>
		{#if newest}<h3>{t().server.update(newest)}</h3>{/if}
		<p>{t().server.updateText}</p>
		<Command text="curl -fsSL https://kisinode.kevincode.space/install.sh | sudo sh" />
	</div>
{/if}

<style>
	div {
		display: flex;
		flex-direction: column;
		gap: 8px;
		padding-left: 14px;
		border-left: 3px solid var(--mine);
	}

	h3 {
		margin: 0;
		font-size: 16px;
	}
</style>
