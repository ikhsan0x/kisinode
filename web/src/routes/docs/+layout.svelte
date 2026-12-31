<script lang="ts">
	import Shell from '#lib/docs/Shell.svelte';
	import type { LayoutProps } from './$types';

	let { data, children }: LayoutProps = $props();
</script>

<Shell language="en" menu={data.menu}>{@render children()}</Shell>
