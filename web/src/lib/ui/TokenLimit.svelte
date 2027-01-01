<script lang="ts">
	import { movesTokens, nameFunction } from '#lib/abi.ts';
	import { formatToken } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { limitOf, type Target } from '#lib/sessionTargets.ts';
	import { tokenOf } from '#lib/tokens.ts';

	/** How many tokens a session can send through one of its targets, and what the limit
	 * does not cover. */
	let { targets, index }: { targets: Target[]; index: number } = $props();
	const target = $derived(targets[index]);
	const shown = $derived(limitOf(targets, index, movesTokens));
</script>

{#if shown.all}
	<p class="error"><b>{t().sessions.allTokens}</b></p>
{/if}
{#if shown.limit !== null}
	{@render limited(shown.limit)}
{/if}
{#if shown.uncounted.length > 0}
	<div class="error">
		<p><b>{t().sessions.uncounted}</b></p>
		<p class="mono small">
			{#each shown.uncounted as name (name)}
				<span>{#await nameFunction(target.contract, name)}0x{name}{:then text}{text}{/await}</span>
			{/each}
		</p>
	</div>
{/if}

{#snippet limited(units: string)}
	{#await tokenOf(target.contract) then token}
		<p>
			<span class="muted">{t().sessions.tokens}</span>
			{token ? formatToken({ ...token, units }, 18) : BigInt(units)}
		</p>
	{/await}
	<p class="small muted">{t().sessions.nft}</p>
{/snippet}

<style>
	.mono {
		display: flex;
		flex-wrap: wrap;
		gap: 0 12px;
		overflow-wrap: anywhere;
	}
</style>
