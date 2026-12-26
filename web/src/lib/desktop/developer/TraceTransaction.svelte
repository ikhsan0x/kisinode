<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { RpcError } from '#lib/rpc.ts';
	import * as texts from '../texts/developer.ts';
	import { pick } from '../texts/index.ts';
	import { follow, type Frame } from './trace.ts';
	import TraceFrame from './TraceFrame.svelte';

	const all = $derived(pick(texts));
	const text = $derived(all.trace);
	const field = $props.id();

	/** Starts with something of the user, preferably a call of a contract. */
	const recent = app.history.filter(({ height }) => height !== null);
	let id = $state((recent.find(({ kind }) => kind === 'call') ?? recent.at(0))?.id ?? '');
	let busy = $state(false);
	let failure = $state('');
	let frame = $state.raw<Frame>();

	async function run(event: SubmitEvent) {
		event.preventDefault();
		if (busy) return;
		busy = true;
		failure = '';
		frame = undefined;
		try {
			frame = await follow(id);
		} catch (error) {
			failure = error instanceof RpcError && error.code ? error.message : all.noAnswer;
		} finally {
			busy = false;
		}
	}
</script>

<form class="stack" onsubmit={run}>
	<div>
		<label class="label" for={field}>{text.id}</label>
		<input
			id={field}
			class="field mono"
			autocomplete="off"
			spellcheck="false"
			placeholder="0x…"
			required
			bind:value={id}
		/>
		<p class="small muted">{text.note}</p>
	</div>
	{#if failure}<p class="error" role="alert">{failure}</p>{/if}
	<button class="button" disabled={busy}>{busy ? all.running : text.follow}</button>
</form>
{#if frame}
	<!-- svelte-ignore a11y_no_noninteractive_tabindex (scrolls with the keys) -->
	<div class="card scroller" role="region" aria-label={text.tree} tabindex="0">
		<ul><TraceFrame {frame} /></ul>
	</div>
{/if}

<style>
	.small {
		margin-top: 6px;
	}

	.card {
		max-height: 50dvh;
		padding-block: 8px;
		overflow-y: auto;
	}

	/* As wide as the longest line, so that all numbers are below each other */
	ul {
		width: max-content;
		min-width: 100%;
	}
</style>
