<script lang="ts">
	/** One or two words about the state of something. */
	let { text, kind }: { text: string; kind?: 'good' | 'bad' } = $props();
</script>

<span class={kind}>{text}</span>

<style>
	span {
		flex: none;
		padding: 2px 9px;
		border-radius: 7px;
		background: var(--cell);
		font-size: 12.5px;
		font-weight: 600;
		white-space: nowrap;
	}

	.good {
		color: var(--accent);
	}

	.bad {
		color: var(--red);
	}
</style>
