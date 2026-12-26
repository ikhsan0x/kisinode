<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { formatDuration, formatInteger } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import Panel from '../Panel.svelte';
	import { pick } from '../texts/index.ts';
	import * as texts from '../texts/network.ts';

	let { flex }: { flex?: string } = $props();

	const text = $derived(pick(texts));
	const latencies = $derived(new Map(app.status?.latencies));
</script>

{#snippet aside()}
	{#if app.links.length > 0}
		<span class="small muted">{t().node.connections(app.links.length)}</span>
	{/if}
{/snippet}

<Panel title={text.nodes} {aside} {flex}>
	<div class="scroller">
		<table class="table">
			<thead>
				<tr>
					<th scope="col">{text.node}</th>
					<th scope="col">{text.kind}</th>
					<th scope="col" class="right">{text.answers}</th>
					<th scope="col" class="right">{text.since}</th>
				</tr>
			</thead>
			<tbody>
				<tr>
					<th scope="row">{text.thisBrowser}</th>
					<td>{text.browser}</td>
					<td class="right muted">–</td>
					<td class="right muted">{t().node.running.toLowerCase()} {formatDuration(app.now - app.startedAt)}</td>
				</tr>
				{#each app.links as { peer, kind, name, since } (peer)}
					<tr>
						<th scope="row">{name ?? t().node.browser}</th>
						<td>{kind === 'server' ? text.server : text.browser}</td>
						<td class="right">
							{latencies.has(peer) ? `${formatInteger(latencies.get(peer)!)} ms` : '…'}
						</td>
						<td class="right">{formatDuration(app.now - since / 1000)}</td>
					</tr>
				{/each}
			</tbody>
		</table>
	</div>
	<p class="small muted">{app.links.length > 0 ? t().node.latency : t().node.none}</p>
</Panel>

<style>
	th[scope='row'] {
		overflow-wrap: anywhere;
	}

	td {
		white-space: nowrap;
	}

	.small {
		margin-top: 10px;
	}

	span.small {
		margin: 0;
	}
</style>
