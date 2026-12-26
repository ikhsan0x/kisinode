<script lang="ts">
	import { movesTokens } from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import { formatToken } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Permissions } from '#lib/node/types.ts';

	/** How many tokens a session can send, if it can send any. */
	let { target }: { target: Permissions['targets'][number] } = $props();
	const moves = $derived(target.functions.some(movesTokens));
</script>

{#if moves}
	{#if target.tokens === null}
		<p class="error"><b>{t().sessions.allTokens}</b></p>
	{:else}
		{#await app.call('account', target.contract) then { token }}
			<p>
				<span class="muted">{t().sessions.tokens}</span>
				{token ? formatToken({ ...token, units: target.tokens }, 18) : BigInt(target.tokens)}
			</p>
		{/await}
	{/if}
{/if}
