<script lang="ts">
	/** Where a new wallet gets its first KISI. */
	import { app } from '#lib/app.svelte.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { here } from '#lib/view.ts';
</script>

<div>
	<h2>{t().home.empty}</h2>
	<p class="muted">{app.faucet ? t().home.emptyFaucet : t().home.emptyText}</p>
</div>
{#if app.faucet}
	<a class="button fit" href="{app.faucet}?a={app.address}&l={settings.language}" target="_blank" rel="noreferrer">
		{t().home.freeCoins}
	</a>
{:else}
	<a class="button fit" href={here('/receive')}>{t().home.emptyAction}</a>
{/if}

<style>
	h2 {
		font-size: 15px;
		font-weight: 600;
	}
</style>
