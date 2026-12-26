<script lang="ts">
	import '#lib/desktop/desktop.css';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import Frame from '#lib/desktop/Frame.svelte';
	import Gate from '#lib/ui/Gate.svelte';
	import { other } from '#lib/view.ts';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();

	// Somebody has opened the link of a computer on a phone
	if (matchMedia('(max-width: 700px)').matches) void goto(other(page.url), { replaceState: true });
</script>

<Gate>
	{#if app.phase === 'ready'}
		<Frame>{@render children()}</Frame>
	{:else}
		{@render children()}
	{/if}
</Gate>
