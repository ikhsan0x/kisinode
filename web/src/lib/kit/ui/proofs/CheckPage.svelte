<script lang="ts">
	/** Checking inside of the wallet. */
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as texts from '#lib/kit/texts/proofs.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import Page from '#lib/ui/Page.svelte';
	import { here, isDesktop } from '#lib/view.ts';
	import KitGate from '../KitGate.svelte';
	import CheckView from './CheckView.svelte';
	import ProofTabs from './ProofTabs.svelte';
</script>

<Page title={isDesktop() ? pick(common).menu.proofs : pick(texts).list.check} back={isDesktop() ? undefined : here('/proofs')}>
	<ProofTabs />
	<KitGate>
		<CheckView contract={app.kit!.proofs} />
	</KitGate>
</Page>
