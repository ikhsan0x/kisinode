<script lang="ts">
	/** In groups of four, which are easy to compare. All of them count. */
	let { address }: { address: string } = $props();

	const parts = $derived(address.slice(4).match(/.{1,4}/g) ?? []);
</script>

<span class="address" data-address={address}>
	<span>{address.slice(0, 4)}</span>
	{#each parts as part, i (i)}<b>{part}</b>{/each}
</span>

<style>
	.address {
		display: flex;
		flex-wrap: wrap;
		gap: 2px 10px;
		font-family: var(--mono);
		font-size: 16px;
	}

	b {
		color: var(--accent);
		font-weight: 500;
	}
</style>
