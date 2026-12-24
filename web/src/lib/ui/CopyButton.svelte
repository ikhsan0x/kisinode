<script lang="ts">
	import { t } from '#lib/i18n/index.svelte.ts';
	import Icon from './Icon.svelte';

	let { text, label }: { text: string; label: string } = $props();
	let copied = $state(false);
	let timer: ReturnType<typeof setTimeout>;

	async function copy() {
		await navigator.clipboard.writeText(text);
		copied = true;
		clearTimeout(timer);
		timer = setTimeout(() => (copied = false), 2000);
	}
</script>

<button type="button" aria-label="{t().common.copy}: {label}" onclick={copy}>
	<span class="mono">{label}</span>
	<Icon name={copied ? 'check' : 'copy'} size={16} />
	<span class="status" role="status">{copied ? t().common.copied : ''}</span>
</button>

<style>
	button {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		min-height: 44px;
		color: var(--muted);
	}

	/* Only for screen readers */
	.status {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
	}
</style>
