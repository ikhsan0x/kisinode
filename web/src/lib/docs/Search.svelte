<script lang="ts">
	/** Search over all pages. The index is only loaded once somebody opens it. */
	import { tick } from 'svelte';
	import { afterNavigate, goto } from '$app/navigation';
	import type { SettingsLanguage } from '../settings.svelte';
	import Icon from '../ui/Icon.svelte';
	import { docsPath } from './paths.ts';
	import { prepare, search, type Indexed } from './search.ts';
	import { docs } from './texts.ts';

	let { language }: { language: SettingsLanguage } = $props();
	const texts = $derived(docs[language].search);

	let dialog = $state<HTMLDialogElement>();
	let field = $state<HTMLInputElement>();
	let query = $state('');
	let selected = $state(0);
	let index = $state.raw<ReturnType<typeof prepare>>();
	let failed = $state(false);
	let loading = false;

	const results = $derived(index ? search(index, query) : []);

	async function load() {
		if (index || loading) return;
		loading = true;
		failed = false;
		try {
			const response = await fetch(`${docsPath(language)}/search.json`);
			if (!response.ok) throw new Error(response.statusText);
			index = prepare((await response.json()) as Indexed[]);
		} catch {
			failed = true;
		}
		loading = false;
	}

	export function open() {
		if (dialog?.open) return;
		dialog?.showModal();
		field?.select();
		void load();
	}

	function shortcut(event: KeyboardEvent) {
		const typing = (event.target as Element).closest?.('input, textarea, select, [contenteditable]');
		const slash = event.key === '/' && !typing && !event.ctrlKey && !event.metaKey && !event.altKey;
		if (slash || (event.key.toLowerCase() === 'k' && (event.ctrlKey || event.metaKey))) {
			event.preventDefault();
			open();
		}
	}

	async function keys(event: KeyboardEvent) {
		if (event.key === 'Escape') {
			// A search field would first only empty itself
			event.preventDefault();
			dialog?.close();
		} else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
			event.preventDefault();
			const step = event.key === 'ArrowDown' ? 1 : -1;
			selected = (selected + step + results.length) % (results.length || 1);
			await tick();
			document.getElementById(`result-${selected}`)?.scrollIntoView({ block: 'nearest' });
		} else if (event.key === 'Enter' && results[selected]) {
			event.preventDefault();
			dialog?.close();
			void goto(results[selected].url);
		}
	}

	afterNavigate(() => dialog?.close());
</script>

<svelte:window onkeydown={shortcut} />

<!-- A click beside the box, which is a click on the dialog itself, closes it -->
<dialog
	bind:this={dialog}
	aria-label={texts.title}
	onclick={(event) => event.target === dialog && dialog?.close()}
>
	<div class="box">
		<div class="top">
			<input
				bind:this={field}
				bind:value={query}
				class="field"
				type="search"
				role="combobox"
				aria-label={texts.title}
				aria-expanded={results.length > 0}
				aria-controls="results"
				aria-activedescendant={results[selected] ? `result-${selected}` : undefined}
				placeholder={texts.placeholder}
				autocomplete="off"
				spellcheck="false"
				oninput={() => (selected = 0)}
				onkeydown={keys}
			/>
			<button type="button" aria-label={texts.close} onclick={() => dialog?.close()}>
				<Icon name="close" size={20} />
			</button>
		</div>
		<p class="note" role="status">
			{#if failed}
				{texts.failed}
			{:else if !query.trim()}
				{texts.hint}
			{:else if !index}
				{texts.loading}
			{:else if results.length === 0}
				{texts.none}
			{:else}
				{texts.results(results.length)}
			{/if}
		</p>
		<div id="results" role="listbox" aria-label={texts.title}>
			{#each results as result, i (result.url)}
				<a
					id="result-{i}"
					role="option"
					aria-selected={i === selected}
					href={result.url}
					onmousemove={() => (selected = i)}
					onclick={() => dialog?.close()}
				>
					<b>{result.title}</b>
					{#if result.heading}<span class="heading">{result.heading}</span>{/if}
					<span class="snippet">
						{#each result.snippet as part, j (j)}{#if part.hit}<mark>{part.text}</mark>{:else}{part.text}{/if}{/each}
					</span>
				</a>
			{/each}
		</div>
	</div>
</dialog>

<style>
	dialog {
		width: min(640px, calc(100vw - 24px));
		max-width: none;
		max-height: min(560px, calc(100dvh - 24px));
		margin: max(12px, 8vh) auto auto;
		padding: 0;
		border: 0;
		border-radius: 16px;
		background: var(--panel);
		color: var(--text);
		box-shadow: 0 24px 64px rgb(0 0 0 / 0.4), 0 0 0 1px var(--line);
	}

	dialog::backdrop {
		background: var(--scrim);
	}

	.box {
		display: flex;
		flex-direction: column;
		max-height: inherit;
		padding: 12px 12px 8px;
	}

	dialog[open] {
		display: flex;
		flex-direction: column;
	}

	.top {
		display: flex;
		gap: 4px;
	}

	.top button {
		display: grid;
		flex: none;
		place-items: center;
		width: 48px;
		border-radius: 10px;
	}

	input::-webkit-search-cancel-button {
		display: none;
	}

	.note {
		padding: 10px 4px 6px;
		color: var(--muted);
		font-size: 14px;
	}

	#results {
		min-height: 0;
		overflow-y: auto;
		overscroll-behavior: contain;
	}

	a {
		display: grid;
		gap: 2px;
		padding: 10px 12px;
		border-radius: 10px;
		color: var(--text);
		text-decoration: none;
		overflow-wrap: anywhere;
	}

	[aria-selected='true'] {
		background: var(--cell);
	}

	.heading {
		color: var(--accent);
		font-size: 14px;
	}

	.snippet {
		color: var(--muted);
		font-size: 14px;
	}

	mark {
		background: none;
		color: var(--text);
		font-weight: 700;
	}
</style>
