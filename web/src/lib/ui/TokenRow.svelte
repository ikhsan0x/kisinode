<script lang="ts">
	import { formatToken, shortAddress } from '#lib/format.ts';
	import type { TokenBalance } from '#lib/node/types.ts';
	import { here } from '#lib/view.ts';

	let { token, hidden = false }: { token: TokenBalance; hidden?: boolean } = $props();
</script>

<a href="{here('/token')}?a={token.address}">
	<span class="letter" aria-hidden="true">{[...token.symbol][0]}</span>
	<span class="name">
		{token.name}<br />
		<span class="small muted">{shortAddress(token.address)}</span>
	</span>
	<span class="amount numeric">{hidden ? '••••••' : formatToken(token)}</span>
</a>

<style>
	a {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 52px;
		color: var(--text);
		text-decoration: none;
	}

	.letter {
		display: flex;
		flex: none;
		align-items: center;
		justify-content: center;
		width: 32px;
		height: 32px;
		border-radius: 50%;
		background: var(--cell);
		font-weight: 700;
	}

	.name {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		font-weight: 500;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.amount {
		max-width: 55%;
		overflow: hidden;
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
</style>
