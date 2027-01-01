<script lang="ts">
	import { goto } from '$app/navigation';
	import { app } from '#lib/app.svelte.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import ContractTabs from '#lib/desktop/contracts/ContractTabs.svelte';
	import Facts from '#lib/desktop/Facts.svelte';
	import Panel from '#lib/desktop/Panel.svelte';
	import * as texts from '#lib/desktop/texts/contracts.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import ContractsSoon from '#lib/ui/ContractsSoon.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import TokenForm from '#lib/ui/TokenForm.svelte';
	import { here } from '#lib/view.ts';

	const text = $derived(pick(texts));

	// With contracts for tokens, there is a better page
	$effect(() => {
		if (app.kit) void goto(here('/tokens'), { replaceState: true });
	});
</script>

<Page title={text.title} wide>
	<ContractTabs />
	<ContractsSoon />
	<div class="flow">
		<Panel title={t().contracts.newToken} flex="3 1 460px"><TokenForm /></Panel>
		<Panel title={text.tokenGets} flex="2 1 300px">
			<Facts>
				<Fact label={text.standard}>ERC-20</Fact>
				<Fact label={text.decimals}>18</Fact>
				<Fact label={text.owner}>{text.you}</Fact>
				<Fact label={text.changes}>{text.nothing}</Fact>
			</Facts>
			<div class="note"><Note>{t().contracts.tokenNote}</Note></div>
		</Panel>
	</div>
</Page>

<style>
	.note {
		margin-top: 12px;
	}
</style>
