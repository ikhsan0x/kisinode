<script lang="ts">
	import { nameFunction } from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, formatUntil } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Permissions } from '#lib/node/types.ts';
	import AddressLink from './AddressLink.svelte';
	import Fact from './Fact.svelte';
	import TokenLimit from './TokenLimit.svelte';

	/** What a session may do, line by line. Nothing may be left out. */
	let { permissions }: { permissions: Permissions } = $props();
</script>

<Fact label={t().sessions.until}>{formatUntil(permissions.expires, app.now)}</Fact>
<Fact label={t().sessions.left}>{formatAmount(permissions.limit)} KISI</Fact>
<Fact label={t().sessions.payments}>
	{permissions.payments ? t().sessions.anybody : t().sessions.nobody}
</Fact>
{#each permissions.targets as target, i (i)}
	<div class="target">
		<p><span class="muted">{t().sessions.calls}</span> <AddressLink address={target.contract} /></p>
		<p class="mono small">
			{#each target.functions as name (name)}
				<span>{#await nameFunction(target.contract, name)}0x{name}{:then text}{text}{/await}</span>
			{/each}
		</p>
		<TokenLimit targets={permissions.targets} index={i} />
	</div>
{/each}

<style>
	.target {
		padding: 10px 0;
	}

	.mono {
		display: flex;
		flex-wrap: wrap;
		gap: 0 12px;
		overflow-wrap: anywhere;
	}
</style>
