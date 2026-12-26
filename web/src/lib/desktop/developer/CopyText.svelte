<script lang="ts">
	import { t } from '#lib/i18n/index.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';

	/** Copies something that is too long for the button. */
	let { label, text }: { label: string; text: string } = $props();
	let copied = $state(false);

	async function copy() {
		await navigator.clipboard.writeText(text);
		copied = true;
		setTimeout(() => (copied = false), 1_500);
	}
</script>

<button class="button quiet fit small" type="button" onclick={copy}>
	<Icon name={copied ? 'check' : 'copy'} size={16} />{label}
</button>
<span role="status">{copied ? t().common.copied : ''}</span>

<style>
	/* Only for screen readers */
	span {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
	}
</style>
