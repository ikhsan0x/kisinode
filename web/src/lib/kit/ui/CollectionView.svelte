<script lang="ts">
	/** One collection: how full it is, and who has its tokens. */
	import { app } from '#lib/app.svelte.ts';
	import Panel from '#lib/desktop/Panel.svelte';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { formatInteger, nameOf, shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Note from '#lib/ui/Note.svelte';
	import { here, isDesktop } from '#lib/view.ts';
	import * as common from '../texts/common.ts';
	import { fill } from '../texts/fill.ts';
	import * as tokens from '../texts/tokens.ts';
	import * as unique from '../texts/unique.ts';
	import { collectionAt, isFromFactory } from '../tokens.ts';
	import { tokensIn } from '../unique.ts';
	import Art from './Art.svelte';
	import Empty from './Empty.svelte';
	import Section from './Section.svelte';
	import TokensPage from './TokensPage.svelte';

	const STEP = 20;

	let { address }: { address: string } = $props();

	const text = $derived(pick(unique));
	let shown = $state(4);

	const found = latest(
		async () => {
			// Read here, so that a change asks again
			const count = shown;
			if (!(await isFromFactory(address).catch(() => false))) return null;
			const collection = await collectionAt(address);
			return { ...collection, tokens: await tokensIn(address, collection.minted, count) };
		},
		{ timed: false }
	);
	const person = (owner: string) => (owner === app.address ? pick(common).name.mine : nameOf(owner));
	/** Of a long link, the start and the end. */
	const short = (uri: string) => (uri.length > 30 ? `${uri.slice(0, 14)}…${uri.slice(-12)}` : uri);
	const page = (id: bigint) => `${here('/tokens/unique/one')}?a=${address}&id=${id}`;
</script>

<TokensPage title={text.unique.collection} back="/tokens/collections">
	{#if found.value}
		{const { name, minted, maxSupply, owner } = $derived(found.value)}
		{const list = $derived(found.value.tokens)}
		{const count = $derived(fill(text.collection.count, formatInteger(String(minted)), formatInteger(String(maxSupply))))}
		{#snippet head()}
			<div class="head">
				<Art seed={address} size={64} />
				<div>
					<h2 class="title">{name}</h2>
					<p class="muted numeric" data-testid="count">{count}</p>
					<meter max="100" value={Number((minted * 100n) / (maxSupply || 1n))} aria-label={count}></meter>
				</div>
			</div>
			{#if minted >= maxSupply}
				<Note icon="lock">{pick(tokens).create.mostHint}</Note>
			{:else if owner === app.address}
				<a class="button fit" href="{here('/tokens/make')}?a={address}">{text.collection.make}</a>
			{/if}
		{/snippet}
		{#if isDesktop()}<Panel><div class="stack">{@render head()}</div></Panel>{:else}{@render head()}{/if}

		{#if minted === 0n}
			<Empty title={text.collection.emptyTitle} text={text.collection.nothingYet} />
		{:else}
			<Section title={text.collection.tokens} rows={!isDesktop()}>
				{#if isDesktop()}
					<table class="table">
						<thead>
							<tr><th>{text.collection.no}</th><th>{text.collection.person}</th><th>{text.unique.link}</th></tr>
						</thead>
						<tbody>
							{#each list as { id, owner, uri } (id)}
								<tr data-token={id}>
									<td><a href={page(id)}>{id}</a></td>
									<th scope="row">{person(owner)}</th>
									<td class="mono">{short(uri) || '–'}</td>
								</tr>
							{/each}
						</tbody>
					</table>
				{:else}
					{#each list as { id, owner, uri } (id)}
						<a class="item" href={page(id)} data-token={id}>
							<span class="number numeric">{id}</span>
							<span class="who">
								{person(owner)}
								<span class="mono muted">{short(uri) || text.unique.noLink}</span>
							</span>
						</a>
					{/each}
				{/if}
				{#if minted > BigInt(shown)}
					<button class="link" type="button" onclick={() => (shown += STEP)}>
						{fill(text.make.seeAll, formatInteger(String(minted - BigInt(shown))))}
					</button>
				{/if}
			</Section>
		{/if}

		<Section title={t().transaction.details} rows>
			<Fact label={text.collection.whoMakes}>
				{!owner
					? pick(tokens).create.nobody
					: owner === app.address
						? pick(tokens).create.onlyMe
						: nameOf(owner)}
			</Fact>
			<Fact label={text.collection.address}>
				<CopyButton text={address} label={shortAddress(address)} />
			</Fact>
		</Section>
	{:else if found.value === null}
		<p class="muted" role="status">{text.collection.notFound}</p>
	{/if}
</TokensPage>

<style>
	.head {
		display: flex;
		align-items: center;
		gap: 14px;
	}

	.head > div {
		flex: 1;
		min-width: 0;
	}

	.title {
		font-size: 24px;
	}

	meter {
		display: block;
		width: 100%;
		height: 6px;
		margin-top: 6px;
		border: 0;
		border-radius: 3px;
		background: var(--cell);
		appearance: none;
	}

	meter::-webkit-meter-bar {
		height: 6px;
		border: 0;
		border-radius: 3px;
		background: var(--cell);
	}

	meter::-webkit-meter-optimum-value {
		background: var(--bar);
	}

	meter::-moz-meter-bar {
		background: var(--bar);
	}

	.item {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 52px;
		padding: 5px 0;
		color: var(--text);
		text-decoration: none;
	}

	.number {
		display: flex;
		flex: none;
		align-items: center;
		justify-content: center;
		width: 32px;
		height: 32px;
		border-radius: 50%;
		background: var(--cell);
		font-size: 13px;
		font-weight: 700;
	}

	.who {
		min-width: 0;
		font-weight: 500;
	}

	.who span {
		display: block;
		font-size: 13px;
		font-weight: 400;
	}

	.link {
		align-self: flex-start;
		min-height: 44px;
		color: var(--accent);
		font-size: 14px;
		font-weight: 500;
	}

	a.button {
		text-decoration: none;
	}

	:global(.desktop) .button.fit {
		align-self: flex-start;
	}
</style>
