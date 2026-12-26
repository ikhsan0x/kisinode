<script lang="ts">
	/** Arrows to the blocks before and after this one. */
	import { app } from '#lib/app.svelte.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { here } from '#lib/view.ts';
	import Icon from '../Icon.svelte';

	let { height }: { height: number } = $props();
	const newest = $derived(app.status?.height ?? 0);
</script>

{#if height > 1}
	<a
		class="icon-button"
		href="{here('/block')}?n={height - 1}"
		aria-label={t().block.previous}
		data-sveltekit-replacestate
	>
		<Icon name="back" size={22} />
	</a>
{/if}
{#if height < newest}
	<a
		class="icon-button"
		href="{here('/block')}?n={height + 1}"
		aria-label={t().block.next}
		data-sveltekit-replacestate
	>
		<Icon name="next" size={22} />
	</a>
{/if}
