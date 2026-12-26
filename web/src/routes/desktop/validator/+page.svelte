<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import OwnValidator from '#lib/desktop/OwnValidator.svelte';
	import Panel from '#lib/desktop/Panel.svelte';
	import ValidatorsTable from '#lib/desktop/ValidatorsTable.svelte';
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as texts from '#lib/desktop/texts/staking.ts';
	import { formatInteger, formatPercent } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import StakingSoon from '#lib/ui/StakingSoon.svelte';
	import Tiles from '#lib/ui/Tiles.svelte';
	import { here } from '#lib/view.ts';

	const text = $derived(pick(texts));
	const words = $derived(t().validator);
	const status = $derived(app.status);
	const working = latest(() => app.call('validators'));
	const stakes = latest(() => app.call('stakes'), { timed: false });
	const blocks = $derived((working.value ?? []).reduce((sum, { blocks }) => sum + blocks, 0));
	/** Then the chain depends on a single one. */
	const tooStrong = $derived(
		!!stakes.value?.rewardsFrom && stakes.value.validators.some(({ votes }) => votes > 100 / 3)
	);
</script>

<Page title={words.title} back={here('/stake')} wide>
	{#if status && working.value}
		<Tiles
			columns={4}
			tiles={[
				{ label: words.active, value: formatInteger(working.value.length), note: words.quorum },
				{ label: words.slot, value: t().common.seconds(status.slotSeconds) },
				{ label: words.counted, value: formatInteger(blocks) },
				{
					label: words.share,
					value: formatPercent(1 - status.communityPercent / 100),
					note: words.shareNote(formatPercent(status.communityPercent / 100))
				}
			]}
		/>
	{/if}
	<StakingSoon stakes={stakes.value} />
	{#if tooStrong}<Note>{words.tooStrong}</Note>{/if}
	<Panel title={text.all}><ValidatorsTable stakes={stakes.value} /></Panel>
	<div class="columns">
		<Panel title={words.howTitle}>
			<ul>
				{#each words.how as line (line)}<li>{line}</li>{/each}
			</ul>
		</Panel>
		{#if status?.staking}<OwnValidator stakes={stakes.value} />{/if}
	</div>
</Page>

<style>
	.columns {
		--columns: minmax(0, 2.17fr) minmax(300px, 1fr);
		align-items: start;
	}

	ul {
		display: flex;
		flex-direction: column;
		gap: 8px;
		max-width: 74ch;
		font-size: 14px;
	}

	li {
		padding-left: 14px;
		border-left: 2px solid var(--line);
	}
</style>
