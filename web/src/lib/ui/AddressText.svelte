<script lang="ts">
	/** Highlights what people compare: the first and the last four characters. */
	let { address }: { address: string } = $props();

	const body = $derived(address.slice(4));
	const middle = $derived(body.slice(4, -4).match(/.{1,4}/g) ?? []);
</script>

<span class="address" data-address={address}>
	<span>{address.slice(0, 4)}</span>
	<b>{body.slice(0, 4)}</b>
	{#each middle as part, i (i)}<span>{part}</span>{/each}
	<b>{body.slice(-4)}</b>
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
