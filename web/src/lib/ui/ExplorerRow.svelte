<script lang="ts">
	import type { Snippet } from 'svelte';
	import { app } from '#lib/app.svelte.ts';
	import { formatAgo } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';

	interface Props {
		icon: Snippet;
		/** Leads to the details. The whole row reacts to it. */
		title: string;
		href: string;
		/** Unix time in seconds, or `null` while it still waits. */
		time: number | null;
		/** Two lines in the middle. */
		first: Snippet;
		second: Snippet;
		/** Facts that only fit on large screens, each with a label. */
		extra: [value: string, label: string][];
		amount: string;
		amountLabel: string;
	}

	let { icon, title, href, time, first, second, extra, amount, amountLabel }: Props = $props();
</script>

<div class="row numeric">
	<span class="icon">{@render icon()}</span>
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
	{#each extra as [value, label] (label)}
		<span class="lines extra">
			<span>{value}</span>
			<span class="small muted">{label}</span>
		</span>
	{/each}
	<span class="end">
		<span class="amount">{amount}</span>
		<span class="small muted extra">{amountLabel}</span>
	</span>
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

	.icon {
		display: none;
		align-items: center;
		justify-content: center;
		width: 36px;
		height: 36px;
		border-radius: 9px;
		background: var(--cell);
		color: var(--muted);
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

	.extra {
		display: none;
	}

	.end {
		max-width: 42%;
		text-align: right;
	}

	.amount {
		display: inline-block;
		padding: 3px 6px;
		border-radius: 7px;
		background: var(--cell);
		font-size: 12px;
		font-weight: 500;
	}

	@container (min-width: 420px) {
		.icon {
			display: flex;
		}

		.lines {
			flex-basis: 104px;
		}

		.middle {
			flex: 1;
		}

		.middle :global(.mono) {
			font-family: var(--mono);
		}

		.row {
			gap: 12px;
		}

		.main {
			font-size: 15px;
		}

		.amount {
			padding: 3px 8px;
			font-size: 13px;
		}
	}

	@container (min-width: 760px) {
		.lines {
			flex-basis: 132px;
		}

		.extra {
			display: flex;
		}

		.end {
			min-width: 130px;
		}

		.end .extra {
			display: block;
		}

		.end .amount {
			padding: 0;
			background: none;
			font-size: inherit;
		}
	}
</style>
