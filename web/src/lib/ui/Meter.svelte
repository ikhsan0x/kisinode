<script lang="ts">
	/** How much of a limit is used, from 0 to 1. The number stands next to it. */
	let { share }: { share: number } = $props();
</script>

<span aria-hidden="true"><span style:width="{Math.min(1, share) * 100}%"></span></span>

<style>
	span {
		display: block;
		height: 6px;
		border-radius: 3px;
		background: var(--cell);
	}

	span > span {
		min-width: 3px;
		background: var(--bar);
	}
</style>
