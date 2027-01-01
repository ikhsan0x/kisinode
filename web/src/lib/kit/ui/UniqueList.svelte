<script lang="ts">
	/** The unique tokens that this wallet owns. */
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import Note from '#lib/ui/Note.svelte';
	import { here, isDesktop } from '#lib/view.ts';
	import { fill } from '../texts/fill.ts';
	import * as unique from '../texts/unique.ts';
	import { MOST_SHOWN, ownedTokens } from '../unique.ts';
	import Art from './Art.svelte';
	import Empty from './Empty.svelte';
	import Section from './Section.svelte';
	import TokensPage from './TokensPage.svelte';
	import UniqueChoice from './UniqueChoice.svelte';

	const text = $derived(pick(unique).unique);
	const syncing = $derived(app.status?.syncing);

	let most = $state(MOST_SHOWN);

	/** Asks again once something has happened to this wallet. */
	const found = $derived.by(() => {
		void app.history;
		void syncing;
		return ownedTokens(most);
	});
	const isStranger = (address: string) => address !== app.address && !settings.nameOf(address);
</script>

<TokensPage title={text.title} back="/more" tabs wide>
	<UniqueChoice value="yours" />
	{#await found}
		<p class="muted" role="status">{t().common.loading}</p>
	{:then { tokens, more }}
		{#snippet cards()}
			<ul>
				{#each tokens as { collection, id, name, creator } (`${collection} ${id}`)}
					<li>
						<a href="{here('/tokens/unique/one')}?a={collection}&id={id}">
							<span class="picture"><Art seed="{collection} {id}" /></span>
							<b>{name}</b>
							<span class="small muted">{fill(text.number, id)}</span>
							{#if isStranger(creator)}<span class="small muted">{text.stranger}</span>{/if}
						</a>
					</li>
				{/each}
			</ul>
		{/snippet}
		{#if tokens.length === 0}
			<Empty title={text.none} text="{text.intro} {text.noneText}">
				{#snippet actions()}
					<a class="button quiet fit" href={here('/tokens/collections/new')}>{pick(unique).collection.create}</a>
				{/snippet}
			</Empty>
		{:else}
			{#if isDesktop()}<Section title={text.title}>{@render cards()}</Section>{:else}{@render cards()}{/if}
			{#if more}
				<p class="small muted">{fill(text.someOf, tokens.length)}</p>
				<button class="button quiet fit" type="button" onclick={() => (most += MOST_SHOWN)}>
					{t().explore.more}
				</button>
			{/if}
			<Note icon="eye">{text.noPicture}</Note>
		{/if}
	{:catch}
		<p class="error" role="alert">{text.cannotList}</p>
	{/await}
</TokensPage>

<style>
	ul {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 8px;
	}

	:global(.desktop) ul {
		grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
		gap: 16px;
	}

	li a {
		display: flex;
		flex-direction: column;
		height: 100%;
		padding: 10px;
		border-radius: 12px;
		background: var(--panel);
		box-shadow: inset 0 0 0 1px var(--rim);
		color: var(--text);
		text-decoration: none;
	}

	:global(.desktop) li a {
		background: var(--ground);
	}

	.picture :global(svg) {
		width: 100%;
		height: auto;
		margin-bottom: 8px;
	}

	a.button {
		text-decoration: none;
	}
</style>
