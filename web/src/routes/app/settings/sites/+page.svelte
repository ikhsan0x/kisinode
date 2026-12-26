<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { formatDay, nameOf } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { here } from '#lib/view.ts';
	import Page from '#lib/ui/Page.svelte';
</script>

<Page title={t().connect.sites} back={here('/settings')}>
	<p>{t().connect.sitesIntro}</p>
	{#each settings.stored.sites as site (site.origin)}
		<div class="card site">
			<span>
				<b>{new URL(site.origin).host}</b>
				<span class="small muted">
					{t().connect.since(formatDay(site.since, app.now))}
					{#if site.address !== app.address}· {nameOf(site.address)}{/if}
				</span>
			</span>
			<button type="button" onclick={() => settings.removeSite(site.origin)}>{t().connect.disconnect}</button>
		</div>
	{:else}
		<p class="muted">{t().connect.noSites}</p>
	{/each}
</Page>

<style>
	.site {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
	}

	b {
		display: block;
		overflow-wrap: anywhere;
		font-weight: 600;
	}

	button {
		min-height: 44px;
		color: var(--accent);
		font-weight: 500;
	}
</style>
