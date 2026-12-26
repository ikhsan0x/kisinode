<script lang="ts">
	import HourlyChart, { hourly } from '#lib/desktop/HourlyChart.svelte';
	import CostsPanel from '#lib/desktop/network/CostsPanel.svelte';
	import MapPanel from '#lib/desktop/network/MapPanel.svelte';
	import NodesPanel from '#lib/desktop/network/NodesPanel.svelte';
	import RulesPanel from '#lib/desktop/network/RulesPanel.svelte';
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as texts from '#lib/desktop/texts/network.ts';
	import Page from '#lib/ui/Page.svelte';

	const text = $derived(pick(texts));
	const stats = hourly();
</script>

<Page title={text.title} wide>
	<div class="flow">
		<MapPanel flex="3 1 480px" />
		<RulesPanel flex="1 1 300px" />
	</div>
	<div class="flow">
		<NodesPanel flex="3 1 480px" />
		<CostsPanel flex="1 1 250px" />
		{#if stats.value !== null}<HourlyChart stats={stats.value} flex="2 1 320px" />{/if}
	</div>
</Page>
