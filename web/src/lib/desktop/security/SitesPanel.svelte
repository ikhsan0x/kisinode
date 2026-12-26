<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { formatDay, nameOf } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import Panel from '../Panel.svelte';
	import { pick } from '../texts/index.ts';
	import * as texts from '../texts/security.ts';

	const text = $derived(pick(texts));
	const sites = $derived(settings.stored.sites);
	/** Only worth a column if some of them know another account. */
	const others = $derived(sites.some(({ address }) => address !== app.address));
</script>

<Panel title={text.sites} flex="1 1 420px">
	{#if sites.length > 0}
		<div class="scroller">
			<table class="table">
				<thead>
					<tr>
						<th scope="col">{text.website}</th>
						{#if others}<th scope="col">{text.knows}</th>{/if}
						<th scope="col">{text.since}</th>
						<th scope="col"><span class="hidden">{t().connect.disconnect}</span></th>
					</tr>
				</thead>
				<tbody>
					{#each sites as { origin, address, since } (origin)}
						<tr>
							<th scope="row">{new URL(origin).host}</th>
							{#if others}<td class="mono">{nameOf(address)}</td>{/if}
							<td>{formatDay(since, app.now)}</td>
							<td class="right">
								<button
									class="button quiet fit small"
									type="button"
									onclick={() => settings.removeSite(origin)}>{t().connect.disconnect}</button
								>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{:else}
		<p class="none">{t().connect.noSites}</p>
	{/if}
	<p class="muted small">{t().connect.sitesIntro}</p>
</Panel>

<style>
	tbody th {
		overflow-wrap: anywhere;
	}

	.none {
		margin-bottom: 6px;
	}

	.small {
		margin-top: 6px;
	}

	.hidden {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
	}
</style>
