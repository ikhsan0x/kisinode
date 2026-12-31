<script lang="ts">
	/** How the server is doing, in one row at the top. */
	import type { IconName } from '../../web/src/lib/ui/icons';
	import { formatBytes, formatPercent } from './format';
	import Icon from './Icon.svelte';
	import { settings, span, t } from './texts.svelte';
	import type { State } from './types';

	let { machine }: { machine: NonNullable<State['machine']> } = $props();

	const locale = $derived(settings.language);
	const bytes = (n: number) => formatBytes(n, locale);
	const percent = (share: number) => formatPercent(share, locale, 0);
	const items = $derived<{ icon: IconName; name: string; share: number; value: string; note: string }[]>([
		{
			icon: 'pulse',
			name: t().server.cpu,
			share: (machine.cpu ?? 0) / 100,
			value: machine.cpu === null ? '–' : percent(machine.cpu / 100),
			note: t().server.cores(machine.cores)
		},
		{
			icon: 'grid',
			name: t().server.memory,
			share: machine.memoryUsed / machine.memoryTotal,
			value: percent(machine.memoryUsed / machine.memoryTotal),
			note: t().server.of(bytes(machine.memoryUsed), bytes(machine.memoryTotal))
		},
		{
			icon: 'server',
			name: t().server.disk,
			share: machine.diskUsed / machine.diskTotal,
			value: percent(machine.diskUsed / machine.diskTotal),
			note: t().server.of(bytes(machine.diskUsed), bytes(machine.diskTotal))
		},
		{
			icon: 'node',
			name: t().server.node,
			share: machine.nodeMemory / machine.memoryTotal,
			value: bytes(machine.nodeMemory),
			note: t().server.up(span(machine.uptime))
		}
	]);
</script>

<ul>
	{#each items as { icon, name, share, value, note } (name)}
		<li class={{ full: share > 0.9 }}>
			<p class="name"><Icon name={icon} size={17} />{name}</p>
			<p class="value numeric">{value}</p>
			<div><i style:width="{Math.min(1, share) * 100}%"></i></div>
			<p class="note">{note}</p>
		</li>
	{/each}
</ul>

<style>
	/* One strip, not four boxes: it is one server */
	ul {
		display: grid;
		grid-template-columns: repeat(4, 1fr);
		border-radius: 14px;
		background: var(--panel);
		box-shadow: inset 0 0 0 1px var(--rim);
	}

	li {
		min-width: 0;
		padding: 16px 20px 14px;
	}

	li + li {
		border-left: 1px solid var(--line);
	}

	.name {
		display: flex;
		align-items: center;
		gap: 8px;
		color: var(--muted);
		font-size: 14px;
	}

	.value {
		margin: 2px 0 8px;
		font-size: 26px;
		font-weight: 700;
		line-height: 1.2;
	}

	div {
		height: 5px;
		border-radius: 3px;
		background: var(--cell);
		overflow: hidden;
	}

	i {
		display: block;
		height: 100%;
		background: var(--mine);
	}

	.full i {
		background: var(--red);
	}

	.full .value {
		color: var(--red);
	}

	.note {
		margin-top: 7px;
		color: var(--muted);
		font-size: 13px;
	}

	@media (max-width: 720px) {
		ul {
			grid-template-columns: 1fr 1fr;
		}

		li {
			padding: 12px 14px;
		}

		li:nth-child(3) {
			border-left: 0;
		}

		li:nth-child(n + 3) {
			border-top: 1px solid var(--line);
		}

		.value {
			font-size: 22px;
		}
	}
</style>
