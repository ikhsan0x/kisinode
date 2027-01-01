<script lang="ts">
	/** How something has ended, in one look. */
	import type { Snippet } from 'svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import type { IconName } from '#lib/ui/icons.ts';

	interface Props {
		kind: 'good' | 'bad' | 'unsure';
		title: string;
		/** Replaces the usual sign of this kind. */
		icon?: IconName;
		children?: Snippet;
		/** Below it, such as buttons. */
		actions?: Snippet;
	}

	let { kind, title, icon, children, actions }: Props = $props();
	const SIGNS = { good: 'check', bad: 'close', unsure: 'help' } as const;
</script>

<section class="card stack" role="status" data-result={kind}>
	<div class="answer">
		<span class="sign {kind}"><Icon name={icon ?? SIGNS[kind]} size={28} width={2.5} /></span>
		<div>
			<h2 class="title">{title}</h2>
			{@render children?.()}
		</div>
	</div>
	{@render actions?.()}
</section>

<style>
	.answer {
		display: flex;
		align-items: flex-start;
		gap: 14px;
	}

	.answer div {
		flex: 1;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.sign {
		display: flex;
		flex: none;
		align-items: center;
		justify-content: center;
		width: 52px;
		height: 52px;
		border-radius: 50%;
		background: var(--cell);
		color: var(--muted);
	}

	.good {
		background: var(--fill);
		color: var(--on-fill);
	}

	.bad {
		border: 2px solid var(--red);
		background: none;
		color: var(--red);
	}

	h2 {
		margin-bottom: 4px;
		font-size: 24px;
	}
</style>
