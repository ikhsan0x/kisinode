<script lang="ts">
	/** The collections that this wallet has made. */
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { formatInteger } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import Group from '#lib/ui/Group.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import { here } from '#lib/view.ts';
	import { fill } from '../texts/fill.ts';
	import * as unique from '../texts/unique.ts';
	import { collectionAt, ownCreations } from '../tokens.ts';
	import Art from './Art.svelte';
	import Empty from './Empty.svelte';
	import TokensPage from './TokensPage.svelte';
	import UniqueChoice from './UniqueChoice.svelte';

	const text = $derived(pick(unique));
	const syncing = $derived(app.status?.syncing);
	const found = $derived.by(() => {
		void app.history;
		void syncing;
		return ownCreations('collection').then((all) => Promise.all(all.map(collectionAt)));
	});
</script>

{#snippet create()}
	<a class="button fit" href={here('/tokens/collections/new')}>{text.collection.create}</a>
{/snippet}

<TokensPage title={text.unique.title} back="/more" tabs>
	<UniqueChoice value="made" />
	{#await found}
		<p class="muted" role="status">{t().common.loading}</p>
	{:then collections}
		{#if collections.length === 0}
			<Empty title={text.unique.noneMade} text={text.unique.noneMadeText} actions={create} />
		{:else}
			<Group>
				{#each collections as { address, name, minted, maxSupply } (address)}
					<a class="collection" href="{here('/tokens/collection')}?a={address}">
						<Art seed={address} size={40} />
						<span class="name">
							{name}
							<span class="small muted">
								{fill(text.collection.count, formatInteger(String(minted)), formatInteger(String(maxSupply)))}
							</span>
						</span>
						<span class="muted"><Icon name="next" size={18} /></span>
					</a>
				{/each}
			</Group>
			<div class="create">{@render create()}</div>
		{/if}
	{:catch}
		<p class="error" role="alert">{text.unique.cannotList}</p>
	{/await}
</TokensPage>

<style>
	.collection {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 54px;
		padding: 6px 0;
		color: var(--text);
		text-decoration: none;
	}

	.name {
		flex: 1;
		min-width: 0;
		font-weight: 500;
	}

	.name span {
		display: block;
		font-weight: 400;
	}

	a.button {
		text-decoration: none;
	}
</style>
