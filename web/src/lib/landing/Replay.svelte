<script lang="ts">
	/** Plays an explanation again. Nothing on this page repeats by itself. */
	let { label, onclick }: { label: string; onclick: () => void } = $props();
</script>

<button type="button" {onclick}>
	<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path d="M5 12a7 7 0 1 0 2.3-5.2M5 4v4h4" /></svg>
	{label}
</button>

<style>
	button {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		min-height: 44px;
		margin-top: 18px;
		color: var(--muted);
		font-size: 15px;
	}

	button:hover {
		color: var(--text);
	}

	path {
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	/* There is nothing to play */
	@media (prefers-reduced-motion: reduce) {
		button {
			display: none;
		}
	}
</style>
