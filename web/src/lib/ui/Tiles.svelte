<script lang="ts">
	interface Tile {
		value: string;
		label: string;
		/** A second fact, in small letters. */
		note?: string;
		/** What stake earns is green everywhere. */
		earns?: boolean;
		href?: string;
	}

	let { tiles, columns }: { tiles: Tile[]; columns: number } = $props();
</script>

{#snippet content({ value, label, note, earns }: Tile)}
	<span class="small muted">{label}</span>
	<strong class={{ apr: earns }}>{value}</strong>
	{#if note}<span class="small muted note">{note}</span>{/if}
{/snippet}

<ul style:--columns={columns}>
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

<style>
	ul {
		display: grid;
		grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
		gap: 8px;
	}

	.tile {
		display: flex;
		flex-direction: column;
		height: 100%;
		padding: 10px 14px;
		border-radius: 12px;
		background: var(--panel);
		box-shadow: inset 0 0 0 1px var(--rim);
		color: var(--text);
		text-decoration: none;
	}

	a.tile:hover {
		background: var(--cell);
	}

	/* Takes a second line instead of cutting anything off */
	strong {
		overflow-wrap: anywhere;
		font-size: 20px;
		font-weight: 700;
	}

	:global(.desktop) ul {
		gap: 16px;
	}

	:global(.desktop) .tile {
		padding: 14px 18px;
		border-radius: 14px;
	}

	:global(.desktop) strong {
		margin: 3px 0 2px;
		font-size: 24px;
		line-height: 1.25;
	}
</style>
