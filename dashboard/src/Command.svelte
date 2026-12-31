<script lang="ts">
	import { t } from './texts.svelte';

	let { text }: { text: string } = $props();
	let copied = $state(false);

	async function copy() {
		// Not there without HTTPS, except on the own computer. The text can be selected
		await navigator.clipboard?.writeText(text);
		copied = true;
		setTimeout(() => (copied = false), 2_000);
	}
</script>

<div>
	<code>{text}</code>
	<button onclick={copy}>{copied ? t().setup.copied : t().setup.copyText}</button>
</div>

<style>
	div {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 4px 4px 4px 14px;
		border-radius: 10px;
		background: var(--ground);
	}

	code {
		flex: 1;
		min-width: 0;
		padding: 8px 0;
		overflow-wrap: anywhere;
	}

	button {
		min-height: 44px;
		padding: 0 14px;
		border-radius: 8px;
		background: var(--cell);
		font-size: 14px;
		font-weight: 650;
	}

	@media (max-width: 480px) {
		div {
			flex-direction: column;
			align-items: stretch;
			gap: 0;
			padding: 6px 6px 6px 12px;
		}

		button {
			align-self: flex-end;
		}
	}
</style>
