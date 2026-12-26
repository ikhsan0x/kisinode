<script lang="ts">
	import { formatDecimal, formatPercent } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { BlockDetails, Status } from '#lib/node/types.ts';
	import Fact from '../Fact.svelte';
	import Meter from '../Meter.svelte';

	let { block, status }: { block: BlockDetails; status: Status } = $props();
</script>

<div class="limit">
	<Fact label={t().block.size}>
		{t().block.sizeOf(
			formatDecimal(block.bytes / 1000),
			formatDecimal(status.maxBlockLen / 1000)
		)}
		<span class="muted">({formatPercent(block.bytes / status.maxBlockLen)})</span>
	</Fact>
	<Meter share={block.bytes / status.maxBlockLen} />
</div>
<div class="limit">
	<Fact label={t().block.gas}>
		{t().block.gasOf(
			formatDecimal(block.gasUsed / 1e6),
			formatDecimal(status.gasLimit / 1e6)
		)}
		<span class="muted">({formatPercent(block.gasUsed / status.gasLimit)})</span>
	</Fact>
	<Meter share={block.gasUsed / status.gasLimit} />
</div>

<style>
	.limit {
		padding-bottom: 12px;
	}
</style>
