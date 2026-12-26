<script lang="ts">
	import Dialog from '#lib/ui/Dialog.svelte';
	import { readList, type Payee, type Problem } from './payees.ts';
	import { pick } from './texts/index.ts';
	import * as texts from './texts/wallet.ts';

	interface Props {
		/** Payees that are there already, and how many there can be. */
		others: number;
		most: number;
		onuse: (payees: Payee[]) => void;
		onclose: () => void;
	}

	let { others, most, onuse, onclose }: Props = $props();

	const text = $derived(pick(texts).list);
	let list = $state('');
	let problems = $state.raw<Problem[]>([]);
	let failure = $state('');

	async function use(event: SubmitEvent) {
		event.preventDefault();
		const read = await readList(list);
		problems = read.problems;
		const count = others + read.payees.length;
		failure = '';
		if (problems.length > 0) return;
		if (read.payees.length === 0) failure = text.empty;
		else if (count > most) failure = text.tooMany(count, most);
		else onuse(read.payees);
	}
</script>

<Dialog label={text.title} {onclose}>
	<h2 class="title">{text.title}</h2>
	<p class="muted">{text.text}</p>
	<form class="stack" onsubmit={use}>
		<div>
			<label class="label" for="list">{text.label}</label>
			<textarea
				id="list"
				class="field mono"
				rows="8"
				autocomplete="off"
				autocapitalize="off"
				spellcheck="false"
				wrap="off"
				placeholder={text.example}
				aria-invalid={problems.length > 0 || !!failure}
				aria-describedby="list-problems"
				bind:value={list}
			></textarea>
			<div id="list-problems" class="error" role="alert">
				{#if failure}<p>{failure}</p>{/if}
				{#if problems.length > 0}
					<ul>
						{#each problems as { line, text: problem } (line)}
							<li><b>{text.line(line)}:</b> {problem}</li>
						{/each}
					</ul>
				{/if}
			</div>
		</div>
		<button class="button">{text.use}</button>
	</form>
</Dialog>

<style>
	h2 {
		font-size: 20px;
	}

	textarea.field {
		padding-block: 12px;
		resize: vertical;
	}

	ul {
		display: flex;
		flex-direction: column;
		gap: 6px;
		margin-top: 4px;
		max-height: 200px;
		overflow: auto;
		overflow-wrap: anywhere;
		font-size: 14px;
	}
</style>
