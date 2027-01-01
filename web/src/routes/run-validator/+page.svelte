<script lang="ts">
	import Guide from '#lib/guide/Guide.svelte';

	let { data } = $props();
</script>

<Guide language="en" released={data.released} />
