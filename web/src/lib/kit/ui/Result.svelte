<script lang="ts">
	/** How something has ended, in one look. */
	import type { Snippet } from 'svelte';
	import Icon from '#lib/ui/Icon.svelte';

	interface Props {
		kind: 'good' | 'bad' | 'unsure';
		title: string;
		children?: Snippet;
	}

	let { kind, title, children }: Props = $props();
	const icon = $derived(({ good: 'check', bad: 'close', unsure: 'help' } as const)[kind]);
</script>

<div class="result {kind}" role="status">
	<span class="sign"><Icon name={icon} size={26} width={2.6} /></span>
	<div>
		<h2>{title}</h2>
		{@render children?.()}
	</div>
</div>

<style>
	.result {
		display: flex;
		align-items: center;
		gap: 14px;
		padding: 16px;
		border-radius: 16px;
		background: var(--panel);
	}

	.sign {
		flex: none;
		display: grid;
		place-items: center;
		width: 48px;
		height: 48px;
		border-radius: 50%;
		background: var(--fill);
		color: var(--on-fill);
	}

	.bad .sign {
		background: none;
		border: 2px solid var(--red);
		color: var(--red);
	}

	.unsure .sign {
		background: none;
		border: 2px solid var(--muted);
		color: var(--muted);
	}

	h2 {
		font-size: 20px;
	}
</style>
