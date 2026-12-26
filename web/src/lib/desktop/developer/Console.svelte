<script lang="ts">
	import { formatInteger } from '#lib/format.ts';
	import { rpc, RpcError } from '#lib/rpc.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import Panel from '../Panel.svelte';
	import * as texts from '../texts/developer.ts';
	import { pick } from '../texts/index.ts';
	import CopyText from './CopyText.svelte';
	import Highlight from './Highlight.svelte';
	import {
		asCurl,
		example,
		lookAround,
		METHODS,
		readRequest,
		usesFilter,
		type Group,
		type Known
	} from './methods.ts';

	/** Asks the public node anything. */
	let { url }: { url: string } = $props();

	const text = $derived(pick(texts));
	const { host } = $derived(new URL(url));

	let known = $state.raw<Known>();
	let query = $state('');
	let chosen = $state('');
	let typed = $state('');
	let busy = $state(false);
	let failure = $state('');
	let answer = $state.raw<{ text: string; ms: number; refused: boolean }>();

	const request = $derived(readRequest(typed));
	const groups = $derived.by(() => {
		const wanted = query.trim().toLowerCase();
		const all = Object.entries(METHODS) as [Group, object][];
		return all
			.map(([group, methods]) => ({
				group,
				names: Object.keys(methods).filter((name) => name.toLowerCase().includes(wanted))
			}))
			.filter(({ names }) => names.length > 0);
	});

	async function choose(name: string) {
		if (!known) return;
		chosen = name;
		answer = undefined;
		failure = '';
		if (usesFilter(name) && !known.filter) {
			const filter = await rpc.ask<string>('eth_newFilter', { fromBlock: known.since }).catch(() => undefined);
			known = { ...known, filter };
		}
		typed = example(name, known);
	}

	// Once, because the examples do not need the newest block
	void lookAround().then((found) => {
		known = found;
		if (!typed) void choose(Object.keys(METHODS.kisinode)[0]);
	});

	async function run() {
		if (busy) return;
		failure = '';
		answer = undefined;
		if (!request) {
			failure = text.badJson;
			return;
		}
		busy = true;
		const start = performance.now();
		const show = (value: unknown, refused = false) => {
			const ms = Math.round(performance.now() - start);
			answer = { text: JSON.stringify(value, null, 2), ms, refused };
		};
		try {
			const { method, params } = request;
			const result = await rpc.ask<unknown>(method, ...params);
			show(result);
			// The next examples can use it
			if (method === 'eth_newFilter') known = { ...known!, filter: String(result) };
			if (method === 'eth_uninstallFilter') known = { ...known!, filter: undefined };
		} catch (error) {
			if (error instanceof RpcError) show({ code: error.code, message: error.message, data: error.data }, true);
			else failure = text.noAnswer;
		} finally {
			busy = false;
		}
	}

	function shortcut(event: KeyboardEvent) {
		if (event.key !== 'Enter' || !(event.ctrlKey || event.metaKey)) return;
		event.preventDefault();
		void run();
	}
</script>

<Panel title={text.methods} flex="1 1 230px">
	<input
		class="field"
		type="search"
		autocomplete="off"
		spellcheck="false"
		aria-label={text.filter}
		placeholder={text.filter}
		bind:value={query}
	/>
	<div class="methods">
		{#each groups as { group, names } (group)}
			<div role="group" aria-label={text.groups[group]}>
				<p>{text.groups[group]}</p>
				{#each names as name (name)}
					<button type="button" title={name} aria-pressed={name === chosen} onclick={() => choose(name)}>
						{name}
					</button>
				{/each}
			</div>
		{:else}
			<p>{text.noMethod}</p>
		{/each}
		<p>{text.overSocket}</p>
	</div>
</Panel>

<Panel title={text.console} flex="3 1 420px">
	{#snippet aside()}<span class="tag">{host}</span>{/snippet}
	<div class="stack">
		<!-- The text area lies exactly over the colored text -->
		<div class="box request">
			<pre aria-hidden="true"><Highlight code={typed} />{'\n'}</pre>
			<textarea
				aria-label={text.request}
				autocomplete="off"
				autocapitalize="off"
				spellcheck="false"
				bind:value={typed}
				onkeydown={shortcut}
			></textarea>
		</div>
		<div class="line">
			<button class="button fit" type="button" disabled={busy || !typed} onclick={run}>
				<Icon name="play" size={18} />{text.run}
			</button>
			<kbd>Ctrl ↵</kbd>
			<span class="muted grow" role="status">
				{#if busy}
					{text.running}
				{:else if answer}
					{text.answeredBy(formatInteger(answer.ms))}
				{/if}
			</span>
			{#if request}<CopyText label={text.curl} text={asCurl(url, request)} />{/if}
		</div>
		{#if failure}<p class="error" role="alert">{failure}</p>{/if}
		{#if answer}
			{#if answer.refused}<p class="error" role="alert">{text.refused}</p>{/if}
			<!-- svelte-ignore a11y_no_noninteractive_tabindex (long answers scroll with the keys) -->
			<div class={['box answer', { refused: answer.refused }]} role="region" aria-label={text.answer} tabindex="0">
				<pre><Highlight code={answer.text} /></pre>
			</div>
			<div class="line"><CopyText label={text.copyAnswer} text={answer.text} /></div>
		{/if}
		<p class="muted small">{text.asks(host)}</p>
	</div>
</Panel>

<style>
	.methods {
		height: 372px;
		margin: 10px -8px 0;
		overflow-y: auto;
	}

	.methods p {
		padding: 10px 12px 4px;
		color: var(--muted);
		font-size: 13px;
	}

	.methods button {
		display: block;
		width: 100%;
		min-height: 36px;
		padding: 0 12px;
		overflow: hidden;
		border-radius: 9px;
		color: var(--muted);
		font: 400 14px var(--mono);
		text-align: left;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.methods button:hover {
		color: var(--text);
	}

	.methods [aria-pressed='true'] {
		background: var(--cell);
		color: var(--text);
		font-weight: 600;
	}

	.box {
		border: 1px solid var(--line);
		border-radius: 10px;
		background: var(--ground);
	}

	.request {
		display: grid;
		border-color: var(--edge);
	}

	pre,
	textarea {
		grid-area: 1 / 1;
		width: 100%;
		margin: 0;
		padding: 14px 16px;
		border: 0;
		background: none;
		font: 400 13.5px/1.6 var(--mono);
		white-space: pre-wrap;
		/* Hashes stay in the line of their name */
		word-break: break-all;
	}

	.refused pre {
		word-break: normal;
		overflow-wrap: anywhere;
	}

	textarea {
		overflow: hidden;
		outline-offset: 2px;
		border-radius: 10px;
		color: transparent;
		caret-color: var(--text);
		resize: none;
	}

	.answer {
		max-height: 420px;
		overflow-y: auto;
	}

	.line {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 10px;
	}

	.grow {
		flex: 1;
		font-size: 14px;
	}
</style>
