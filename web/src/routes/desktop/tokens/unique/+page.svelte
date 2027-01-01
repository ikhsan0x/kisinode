<script lang="ts">
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import Page from '#lib/ui/Page.svelte';
	import { here } from '#lib/view.ts';
</script>

<Page title={pick(common).menu.tokens} back={here('')}><p></p></Page>
