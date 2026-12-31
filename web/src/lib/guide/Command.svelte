<script lang="ts">
	import Icon from '../ui/Icon.svelte';

	/** A line to paste into a terminal. */
	let { text, copy, copied }: { text: string; copy: string; copied: string } = $props();

	let done = $state(false);
	let timer: ReturnType<typeof setTimeout>;
	let code = $state<HTMLElement>();

	async function run() {
		try {
			await navigator.clipboard.writeText(text);
		} catch {
			// Not allowed here, so at least mark it for copying by hand
			if (code) getSelection()?.selectAllChildren(code);
			return;
		}
		done = true;
		clearTimeout(timer);
		timer = setTimeout(() => (done = false), 2000);
	}
</script>

<div class="command">
	<!-- On a narrow screen, an address breaks after a slash rather than inside a word -->
	<code bind:this={code}>{#each text.split(/(?<=[^:/]\/)/) as part, i (i)}{part}<wbr />{/each}</code>
	<button type="button" aria-label="{done ? copied : copy}: {text}" onclick={run}>
		<Icon name={done ? 'check' : 'copy'} size={18} />{done ? copied : copy}
	</button>
	<span class="status" role="status">{done ? copied : ''}</span>
</div>

<style>
	.command {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: flex-end;
		gap: 4px 8px;
		padding: 6px 6px 6px 14px;
		border-radius: 12px;
		background: var(--panel);
		box-shadow: inset 0 0 0 1px var(--line);
	}

	/* The line breaks between words, so the button moves below when it gets narrow */
	code {
		flex: 1 1 15rem;
		min-width: 0;
		padding: 8px 0;
		font-family: var(--mono);
		font-size: 14px;
		overflow-wrap: anywhere;
	}

	button {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		gap: 8px;
		min-width: 100px;
		min-height: 44px;
		padding: 0 12px;
		border-radius: 8px;
		background: var(--cell);
		font-size: 15px;
		font-weight: 600;
	}

	/* So that the address of the installer still fits on one line of the smallest phones */
	@media (max-width: 359px) {
		code {
			font-size: 12px;
		}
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
