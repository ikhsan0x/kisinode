<script lang="ts">
	let { on, label, onchange }: { on: boolean; label: string; onchange: (on: boolean) => void } =
		$props();
</script>

<button type="button" role="switch" aria-checked={on} aria-label={label} onclick={() => onchange(!on)}>
	<span class="track"><span class="knob"></span></span>
</button>

<style>
	button {
		display: flex;
		align-items: center;
		height: 44px;
		margin: -5px -4px -5px 0;
		padding: 0 4px;
	}

	.track {
		width: 48px;
		height: 28px;
		padding: 3px;
		border-radius: 14px;
		background: var(--edge);
		transition: background 0.15s;
	}

	.knob {
		display: block;
		width: 22px;
		height: 22px;
		border-radius: 50%;
		background: #fff;
		transition: transform 0.15s;
	}

	[aria-checked='true'] .track {
		background: var(--on);
	}

	[aria-checked='true'] .knob {
		transform: translateX(20px);
	}

	@media (prefers-reduced-motion: reduce) {
		.track,
		.knob {
			transition: none;
		}
	}
</style>
