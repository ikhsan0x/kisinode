<script lang="ts">
	import { page } from '$app/state';
	import UniqueOne from '#lib/kit/ui/UniqueOne.svelte';

	const params = $derived(page.url.searchParams);
	const address = $derived(params.get('a') ?? '');
	const number = $derived(params.get('id') ?? '');
</script>

{#key `${address} ${number}`}<UniqueOne {address} {number} />{/key}
