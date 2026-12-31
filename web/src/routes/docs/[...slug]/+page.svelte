<script lang="ts">
	import Article from '#lib/docs/Article.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<Article language="en" {data} />
