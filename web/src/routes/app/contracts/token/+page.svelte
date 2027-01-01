<script lang="ts">
	import { goto } from '$app/navigation';
	import { app } from '#lib/app.svelte.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { here } from '#lib/view.ts';
	import ContractsSoon from '#lib/ui/ContractsSoon.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import TokenForm from '#lib/ui/TokenForm.svelte';

	// With contracts for tokens, there is a better page
	$effect(() => {
		if (app.kit) void goto(here('/tokens'), { replaceState: true });
	});
</script>

<Page title={t().contracts.newToken} back={here('/contracts')}>
	<ContractsSoon />
	<TokenForm />
	<Note>{t().contracts.tokenNote}</Note>
</Page>
