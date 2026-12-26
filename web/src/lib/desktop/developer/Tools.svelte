<script lang="ts">
	import type { Component } from 'svelte';
	import { kisiscan } from '#lib/kisiscan.svelte.ts';
	import { rpc } from '#lib/rpc.ts';
	import Dialog from '#lib/ui/Dialog.svelte';
	import type { IconName } from '#lib/ui/icons.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import Panel from '../Panel.svelte';
	import * as texts from '../texts/developer.ts';
	import { pick } from '../texts/index.ts';
	import CheckSignature from './CheckSignature.svelte';
	import Convert from './Convert.svelte';
	import ReadCallData from './ReadCallData.svelte';
	import TraceTransaction from './TraceTransaction.svelte';

	interface Tool {
		icon: IconName;
		title: string;
		component: Component;
		wide?: boolean;
	}

	const text = $derived(pick(texts));
	const tools = $derived<Tool[]>([
		{ icon: 'code', title: text.callData.title, component: ReadCallData },
		{ icon: 'swap', title: text.convert.title, component: Convert },
		{ icon: 'key', title: text.signature.title, component: CheckSignature },
		// Only the public node can run old transactions again
		...(rpc.url
			? [{ icon: 'pulse' as const, title: text.trace.title, component: TraceTransaction, wide: true }]
			: [])
	]);
	let open = $state.raw<Tool>();
</script>

{#snippet label(icon: IconName, title: string)}
	<span class="icon"><Icon name={icon} size={18} width={1.8} /></span>{title}
{/snippet}

<Panel title={text.tools} flex="1 1 270px">
	<ul>
		{#each tools as tool (tool.icon)}
			<li>
				<button type="button" onclick={() => (open = tool)}>{@render label(tool.icon, tool.title)}</button>
			</li>
		{/each}
		{#if kisiscan.site}
			<li>
				<a href="{kisiscan.site}/verify" target="_blank" rel="noreferrer">
					{@render label('check', text.verify)}
				</a>
			</li>
		{/if}
	</ul>
</Panel>

{#if open}
	<Dialog label={open.title} wide={open.wide} onclose={() => (open = undefined)}>
		<h2 class="title">{open.title}</h2>
		<open.component />
	</Dialog>
{/if}

<style>
	li + li {
		border-top: 1px solid var(--line);
	}

	button,
	a {
		display: flex;
		align-items: center;
		gap: 12px;
		width: 100%;
		min-height: 44px;
		color: var(--text);
		font-weight: 500;
		text-align: left;
		text-decoration: none;
	}

	button:hover,
	a:hover {
		color: var(--accent);
	}

	.icon {
		display: flex;
		color: var(--muted);
	}

	h2 {
		font-size: 20px;
	}
</style>
