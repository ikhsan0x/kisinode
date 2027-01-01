<script lang="ts">
	/** Shows its content once the node runs, on networks that have these contracts. */
	import type { Snippet } from 'svelte';
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as common from '../texts/common.ts';

	let { children }: { children: Snippet } = $props();
</script>

{#if app.status && app.kit}
	{@render children()}
{:else if app.status}
	<p role="status">{pick(common).missing}</p>
{/if}
