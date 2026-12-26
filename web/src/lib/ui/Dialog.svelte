<script lang="ts">
	import type { Snippet } from 'svelte';

	interface Props {
		label: string;
		/** On a computer: more room, such as for a table. */
		wide?: boolean;
		onclose: () => void;
		children: Snippet;
	}

	let { label, wide = false, onclose, children }: Props = $props();
</script>

<!-- Clicks on the dialog itself, not on its content, hit the area around it -->
<dialog
	class={{ wide }}
	aria-label={label}
	{onclose}
	onclick={(event) => event.target === event.currentTarget && event.currentTarget.close()}
	{@attach (dialog) => dialog.showModal()}
>
	<div class="stack">{@render children()}</div>
</dialog>

<style>
	dialog {
		width: 100%;
		max-width: 480px;
		max-height: 92dvh;
		margin: auto auto 0;
		padding: 0;
		border: 0;
		border-radius: 20px 20px 0 0;
		background: var(--ground);
		color: var(--text);
	}

	dialog::backdrop {
		background: var(--scrim);
	}

	/* In the middle, because nobody holds a computer in one hand */
	:global(.desktop) dialog {
		max-width: 500px;
		margin: auto;
		border: 1px solid var(--line);
		border-radius: 16px;
	}

	:global(.desktop) dialog.wide {
		max-width: 860px;
	}

	:global(.desktop) dialog div {
		padding: 24px;
	}

	div {
		padding: 20px 16px calc(20px + env(safe-area-inset-bottom));
	}
</style>
