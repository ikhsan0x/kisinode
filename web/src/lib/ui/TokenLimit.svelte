<script lang="ts">
	import { movesTokens, nameFunction } from '#lib/abi.ts';
	import { formatToken } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TokenView } from '#lib/node/types.ts';
	import { limitOf, type Target } from '#lib/sessionTargets.ts';
	import { tokenOf } from '#lib/tokens.ts';

	/** How many tokens a session can send through one of its targets, and what the limit
	 * does not cover. */
	let { targets, index }: { targets: Target[]; index: number } = $props();
	const target = $derived(targets[index]);
	/** What the contract says about itself. In the window for websites, a server tells it. */
	let token = $state.raw<TokenView | null>(null);
	$effect(() => {
		const { contract } = target;
		let outdated = false;
		token = null;
		void tokenOf(contract).then(
			(found) => !outdated && (token = found),
			() => {}
		);
		return () => (outdated = true);
	});
	const shown = $derived(limitOf(targets, index, movesTokens, token !== null));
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
	<p>
		<span class="muted">{t().sessions.tokens}</span>
		{#if token}{formatToken({ ...token, units }, 18)}{/if}
		<span class={{ muted: token !== null }}>{t().sessions.units(BigInt(units).toString())}</span>
	</p>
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
