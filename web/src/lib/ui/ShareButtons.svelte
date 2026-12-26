<script lang="ts">
	import { t } from '#lib/i18n/index.svelte.ts';
	import Icon from './Icon.svelte';

	let { text }: { text: string } = $props();

	let copied = $state(false);
	const canShare = 'share' in navigator;

	async function copy() {
		await navigator.clipboard.writeText(text);
		copied = true;
		setTimeout(() => (copied = false), 2000);
	}

	function share() {
		// Rejects if the user changes their mind
		navigator.share({ text }).catch(() => {});
	}
</script>

<div>
	<button class="button" type="button" onclick={copy}>
		<Icon name={copied ? 'check' : 'copy'} />
		<span aria-live="polite">{copied ? t().common.copied : t().common.copy}</span>
	</button>
	{#if canShare}
		<button class="button quiet" type="button" onclick={share}>
			<Icon name="share" />{t().common.share}
		</button>
	{/if}
</div>

<style>
	div {
		display: flex;
		gap: 8px;
	}
</style>
