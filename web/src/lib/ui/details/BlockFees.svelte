<script lang="ts">
	import { formatAmount, formatGwei } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { BlockDetails, Status } from '#lib/node/types.ts';
	import Fact from '../Fact.svelte';

	let { block, status }: { block: BlockDetails; status: Status } = $props();
</script>

<Fact label={t().block.baseFee}>{formatGwei(block.baseFee)}</Fact>
<Fact label={t().block.fees}>{formatAmount(block.fees)} KISI</Fact>
<Fact label={t().block.toProposer(100 - status.communityPercent)}>
	{formatAmount(block.proposerFees)} KISI
</Fact>
<Fact label={t().block.toCommunity(status.communityPercent)}>
	{formatAmount(block.communityFees)} KISI
</Fact>
