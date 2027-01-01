<script lang="ts">
	import { page } from '$app/state';
	import MintTokens from '#lib/kit/ui/MintTokens.svelte';

	const address = $derived(page.url.searchParams.get('a') ?? '');
</script>

{#key address}<MintTokens {address} />{/key}
