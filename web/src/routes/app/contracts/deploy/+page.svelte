<script lang="ts">
	import { t } from '#lib/i18n/index.svelte.ts';
	import { here } from '#lib/view.ts';
	import ContractsSoon from '#lib/ui/ContractsSoon.svelte';
	import DeployForm from '#lib/ui/DeployForm.svelte';
	import Page from '#lib/ui/Page.svelte';
</script>

<Page title={t().contracts.deploy} back={here('/contracts')}>
	<ContractsSoon />
	<DeployForm />
</Page>
