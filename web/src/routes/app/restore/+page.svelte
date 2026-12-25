<script lang="ts">
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import NewPassword from '#lib/ui/NewPassword.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';

	let text = $state('');
	let suggestions = $state<string[]>([]);
	let failure = $state('');
	let checked = $state(false);

	const count = $derived(text.split(/\s+/).filter(Boolean).length);

	async function suggest() {
		failure = '';
		const last = /\S+$/.exec(text)?.[0] ?? '';
		const found = last.length < 2 ? [] : await app.call('suggestWords', last);
		suggestions = found.length === 1 && found[0] === last ? [] : found;
	}

	function complete(word: string) {
		text = text.replace(/\S+$/, '') + word + ' ';
		suggestions = [];
		document.getElementById('words')?.focus();
	}

	async function check() {
		try {
			await app.call('checkPhrase', text);
			checked = true;
		} catch (error) {
			failure = explain((error as Error).message);
		}
	}
</script>

{#snippet footer()}
	<button class="button" type="button" disabled={count !== 24} onclick={check}>
		{t().common.next}
	</button>
{/snippet}

<Page title={t().restore.title} back={resolve('/app/welcome')} footer={checked ? undefined : footer}>
	{#if checked}
		<h2 class="title">{t().create.passwordTitle}</h2>
		<p class="muted">{t().create.passwordText}</p>
		<NewPassword submit={t().common.done} onsubmit={(password) => app.createWallet(text, password)} />
	{:else}
		<h2 class="title">{t().restore.headline}</h2>
		<p class="muted">{t().restore.text}</p>
		<div>
			<label class="label" for="words">{t().restore.label}</label>
			<textarea
				id="words"
				class="field"
				rows="7"
				autocapitalize="off"
				autocomplete="off"
				spellcheck="false"
				bind:value={text}
				oninput={suggest}
			></textarea>
			<p class="small numeric below">
				<span class="error" role="alert">{failure}</span>
				<span class="muted">{t().restore.count(count)}</span>
			</p>
		</div>
		{#if suggestions.length > 0}
			<div class="suggestions">
				{#each suggestions as word (word)}
					<button type="button" onclick={() => complete(word)}>{word}</button>
				{/each}
			</div>
		{/if}
		<Note icon="lock">{t().restore.note}</Note>
	{/if}
</Page>

<style>
	textarea {
		display: block;
		padding: 12px 14px;
		line-height: 1.6;
		resize: vertical;
	}

	.below {
		display: flex;
		justify-content: space-between;
		gap: 12px;
		margin-top: 6px;
	}

	.suggestions {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
	}

	.suggestions button {
		min-height: 44px;
		padding: 0 14px;
		border-radius: 9px;
		background: var(--cell);
		font-weight: 500;
	}
</style>
