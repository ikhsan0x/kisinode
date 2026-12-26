<script lang="ts">
	import Gate from '#lib/ui/Gate.svelte';
	import WideOffer from '#lib/ui/WideOffer.svelte';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();
</script>

<Gate>
	<WideOffer />
	{@render children()}
</Gate>
