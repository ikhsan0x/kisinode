<script lang="ts">
	/** Covered words show how many there are, but not what they say. */
	let { words, covered = false }: { words: string[]; covered?: boolean } = $props();
</script>

<ol>
	{#each { length: 24 }, i (i)}
		<li>
			<span class="small muted numeric">{i + 1}</span>
			{#if covered}<span class="cover"></span>{:else}<b data-word>{words[i]}</b>{/if}
		</li>
	{/each}
</ol>

<style>
	ol {
		display: grid;
		grid-template-rows: repeat(12, auto);
		grid-template-columns: 1fr 1fr;
		grid-auto-flow: column;
		column-gap: 8px;
	}

	li {
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 36px;
		padding: 0 12px;
		border-top: 1px solid var(--line);
		background: var(--panel);
	}

	li:nth-child(12n + 1) {
		border-top: 0;
		border-radius: 12px 12px 0 0;
	}

	li:nth-child(12n) {
		border-radius: 0 0 12px 12px;
	}

	.numeric {
		width: 20px;
		text-align: right;
	}

	b {
		font-size: 17px;
		font-weight: 500;
	}

	.cover {
		width: 72px;
		height: 10px;
		border-radius: 5px;
		background: var(--cell);
	}
</style>
