<script lang="ts">
	import { t } from '#lib/i18n/index.svelte.ts';
	import { kisiscan } from '#lib/kisiscan.svelte.ts';

	/** Such as `/block/130`. */
	let { path }: { path: string } = $props();
</script>

{#if kisiscan.site}
	<a class="button quiet fit" href="{kisiscan.site}{path}" target="_blank" rel="noreferrer">
		{t().explore.kisiscan}
	</a>
{/if}
