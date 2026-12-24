<script lang="ts">
	interface Tile {
		value: string;
		label: string;
		/** A second fact, in small letters. */
		note?: string;
		href?: string;
	}

	/** `columns` is for phones. With enough room, all tiles stand in one row. */
	let { tiles, columns }: { tiles: Tile[]; columns: number } = $props();
</script>

{#snippet content({ value, label, note }: Tile)}
	<span class="small muted">{label}</span>
	<strong>{value}</strong>
	{#if note}<span class="small muted note">{note}</span>{/if}
{/snippet}

<div class="container">
	<ul style:--columns={columns} style:--count={tiles.length}>
		{#each tiles as tile (tile.label)}
			<li>
				{#if tile.href}
					<a class="tile" href={tile.href}>{@render content(tile)}</a>
				{:else}
					<div class="tile">{@render content(tile)}</div>
				{/if}
			</li>
		{/each}
	</ul>
</div>

<style>
	.container {
		container-type: inline-size;
	}

	ul {
		display: grid;
		grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
		gap: 8px;
	}

	@container (min-width: 760px) {
		ul {
			grid-template-columns: repeat(var(--count), minmax(0, 1fr));
		}
	}

	.tile {
		display: flex;
		flex-direction: column;
		height: 100%;
		padding: 10px 14px;
		border-radius: 12px;
		background: var(--panel);
		color: var(--text);
		text-decoration: none;
	}

	a.tile:hover {
		background: var(--cell);
	}

	strong {
		overflow: hidden;
		font-size: 20px;
		font-weight: 700;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
</style>
