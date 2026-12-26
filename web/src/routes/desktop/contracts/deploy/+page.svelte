<script lang="ts">
	import { functionsOf, isRead } from '#lib/abi.ts';
	import { formatInteger } from '#lib/format.ts';
	import { Draft } from '#lib/draft.svelte.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { kisiscan } from '#lib/kisiscan.svelte.ts';
	import ContractTabs from '#lib/desktop/contracts/ContractTabs.svelte';
	import Facts from '#lib/desktop/Facts.svelte';
	import Panel from '#lib/desktop/Panel.svelte';
	import * as texts from '#lib/desktop/texts/contracts.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import ContractsSoon from '#lib/ui/ContractsSoon.svelte';
	import DeployForm from '#lib/ui/DeployForm.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Page from '#lib/ui/Page.svelte';

	/** Most bytes of code, with what only the constructor needs. */
	const MOST_BYTES = 49_152;

	const text = $derived(pick(texts));
	const draft = new Draft();
	const functions = $derived(functionsOf(draft.abi ?? []));
	const reads = $derived(functions.filter(isRead).length);
	const events = $derived((draft.abi ?? []).filter(({ type }) => type === 'event').length);
</script>

<Page title={text.title} wide>
	<ContractTabs />
	<ContractsSoon />
	<div class="flow">
		<Panel title={t().contracts.deploy} flex="3 1 460px"><DeployForm {draft} /></Panel>
		<div class="stacked side">
			<Panel title={text.contents}>
				{#if draft.compiled}
					<Facts>
						<Fact label={text.codeSize}>
							{text.codeOf(
								formatInteger(draft.compiled.bytecode.length / 2 - 1),
								formatInteger(MOST_BYTES)
							)}
						</Fact>
						{#if draft.abi}
							<Fact label={text.functions}>{text.howMany(functions.length - reads, reads)}</Fact>
							<Fact label={text.eventCount}>{events}</Fact>
						{:else}
							<Fact label={text.abi}>{text.abiMissing}</Fact>
						{/if}
					</Facts>
				{:else}
					<p class="muted">{draft.code.trim() ? text.unreadable : text.contentsNone}</p>
				{/if}
			</Panel>
			<Panel title={text.after}>
				<p class="muted">{text.afterText}</p>
				{#if kisiscan.site}
					<a class="link" href="{kisiscan.site}/verify" target="_blank" rel="noreferrer">{text.verify}</a>
				{/if}
			</Panel>
		</div>
	</div>
</Page>

<style>
	.side {
		flex: 2 1 300px;
	}

	.link {
		display: inline-block;
		margin-top: 10px;
	}
</style>
