<script lang="ts">
	/** The pages about proofs. Only computers show them all at the top. */
	import SubTabs from '#lib/desktop/SubTabs.svelte';
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as texts from '#lib/kit/texts/proofs.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import { here, isDesktop } from '#lib/view.ts';

	const text = $derived(pick(texts).list);
</script>

{#if isDesktop()}
	<SubTabs
		label={pick(common).menu.proofs}
		tabs={[
			{ href: here('/proofs/check'), label: text.check },
			{ href: here('/proofs/issue'), label: text.issue },
			{ href: here('/proofs'), label: text.aboutYou },
			{ href: `${here('/proofs')}?list=by`, label: text.byYou }
		]}
	/>
{/if}
