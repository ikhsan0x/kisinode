<script lang="ts">
	import { pick } from '#lib/desktop/texts/index.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import * as tokens from '#lib/kit/texts/tokens.ts';
	import * as unique from '#lib/kit/texts/unique.ts';
	import Group from '#lib/ui/Group.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
	import { here } from '#lib/view.ts';

	const text = $derived(pick(common));
</script>

<Page title={text.more.title} back={here('')}>
	<Group title={text.more.forAll}>
		<Row icon="shield" label={text.menu.proofs} note={text.more.proofsNote} href={here('/proofs')} />
		<Row icon="people" label={text.menu.shared} note={text.more.sharedNote} href={here('/shared')} />
		<Row icon="coin" label={pick(tokens).create.create} note={text.more.tokenNote} href={here('/tokens')} />
		<Row icon="node" label={pick(unique).unique.title} note={text.more.uniqueNote} href={here('/tokens/unique')} />
	</Group>
	<Group title={text.more.forDevs}>
		<Row icon="code" label={t().contracts.title} note={text.more.contractsNote} href={here('/contracts')} />
	</Group>
</Page>
