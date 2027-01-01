<script lang="ts">
	import { page } from '$app/state';
	import CollectionView from '#lib/kit/ui/CollectionView.svelte';

	const address = $derived(page.url.searchParams.get('a') ?? '');
</script>

{#key address}<CollectionView {address} />{/key}
