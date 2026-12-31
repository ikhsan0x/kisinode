<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import Panel from '#lib/desktop/Panel.svelte';
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as texts from '#lib/desktop/texts/staking.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
	import RunValidator from '#lib/ui/RunValidator.svelte';
	import UptimeFacts from '#lib/ui/UptimeFacts.svelte';
	import { uptimes } from '#lib/uptimes.svelte.ts';
	import { here } from '#lib/view.ts';

	const stakes = latest(() => app.call('stakes'), { timed: false });
	const reliability = uptimes();
	/** Missing before the first check-in. */
	const uptime = $derived(reliability.value?.get(app.address));
</script>

<Page title={t().runValidator.title} back={here('/stake')} wide>
	<div class="columns">
		<div class="stacked"><RunValidator /></div>
		<div class="stacked">
			{#if uptime}
				<Panel title={pick(texts).uptimeOwn}>
					<UptimeFacts {uptime} count={48} stakes={stakes.value} />
				</Panel>
			{/if}
			<Panel title={t().validator.howTitle}>
				<ul>
					{#each t().runValidator.how as line (line)}<li>{line}</li>{/each}
				</ul>
				<Row label={t().runValidator.server} note={t().runValidator.serverNote} href={t().runValidator.serverPath} />
			</Panel>
		</div>
	</div>
</Page>

<style>
	.columns {
		align-items: start;
	}

	ul {
		display: flex;
		flex-direction: column;
		gap: 8px;
		font-size: 14px;
	}

	li {
		padding-left: 14px;
		border-left: 2px solid var(--line);
	}
</style>
