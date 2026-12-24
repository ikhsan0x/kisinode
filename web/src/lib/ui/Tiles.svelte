<script lang="ts">
	let { tiles, columns }: { tiles: [value: string, label: string][]; columns: number } = $props();
</script>

<dl style:--columns={columns}>
	{#each tiles as [value, label] (label)}
		<div>
			<dd class="numeric">{value}</dd>
			<dt class="small muted">{label}</dt>
		</div>
	{/each}
</dl>

<style>
	dl {
		display: grid;
		grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
		gap: 8px;
	}

	div {
		padding: 10px 14px;
		border-radius: 12px;
		background: var(--panel);
	}

	dd {
		overflow: hidden;
		font-size: 20px;
		font-weight: 700;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
</style>
