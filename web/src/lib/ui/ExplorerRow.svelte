<script lang="ts">
	import type { Snippet } from 'svelte';
	import { app } from '#lib/app.svelte.ts';
	import { formatAgo } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';

	interface Props {
		/** Leads to the details. The whole row reacts to it. */
		title: string;
		href: string;
		/** Unix time in seconds, or `null` while it still waits. */
		time: number | null;
		/** Two lines in the middle. */
		first: Snippet;
		second: Snippet;
		amount: string;
	}

	let { title, href, time, first, second, amount }: Props = $props();
</script>

<div class="row numeric">
	<span class="lines">
		<a class="main" {href}>{title}</a>
		<span class="small muted">
			{time === null ? t().transaction.pending : formatAgo(time, app.now)}
		</span>
	</span>
	<span class="lines middle">
		<span>{@render first()}</span>
		<span>{@render second()}</span>
	</span>
	<span class="amount">{amount}</span>
</div>

<style>
	.row {
		position: relative;
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 58px;
		padding: 7px 0;
	}

	.row:hover .main {
		text-decoration: underline;
	}

	.lines {
		display: flex;
		flex: 0 0 86px;
		flex-direction: column;
		min-width: 0;
	}

	.lines > * {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.middle {
		flex: 1;
		font-size: 14px;
	}

	/* The wider letters do not fit next to an amount on a phone */
	.middle :global(.mono) {
		font-family: inherit;
	}

	.main {
		font-size: 14px;
		font-weight: 600;
		text-decoration: none;
	}

	/* Makes the whole row clickable. Links in the middle stay above it */
	.main::after {
		content: '';
		position: absolute;
		inset: 0;
	}

	.amount {
		max-width: 42%;
		padding: 3px 6px;
		border-radius: 7px;
		background: var(--cell);
		font-size: 12px;
		font-weight: 500;
		text-align: right;
	}
</style>
