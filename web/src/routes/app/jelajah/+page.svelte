<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import { formatAgo, formatAmount, formatCost, formatInteger } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { AccountView, BlockView } from '#lib/node/types.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Hexagon from '#lib/ui/Hexagon.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Tiles from '#lib/ui/Tiles.svelte';

	const PAGE = 20;

	let query = $state('');
	let missing = $state(false);
	let account = $state.raw<AccountView>();
	let blocks = $state.raw<BlockView[]>([]);
	let limit = $state(PAGE);

	const status = $derived(app.status);

	$effect(() => {
		const height = app.status?.height;
		if (height === undefined) return;
		app.call('blocks', height + 1, limit).then((found) => (blocks = found), () => {});
	});

	async function search(event: SubmitEvent) {
		event.preventDefault();
		missing = false;
		account = undefined;
		const text = query.trim().toLowerCase();
		if (/^[\d.,]+$/.test(text)) {
			const height = Number(text.replace(/[.,]/g, ''));
			if (await app.call('block', height)) return goto(`${resolve('/app/blok')}?n=${height}`);
		} else if (/^[0-9a-f]{64}$/.test(text)) {
			if (await app.call('transaction', text)) return goto(`${resolve('/app/transaksi')}?id=${text}`);
			const block = blocks.find(({ id }) => id === text);
			if (block) return goto(`${resolve('/app/blok')}?n=${block.height}`);
		} else {
			account = await app.call('account', text).catch(() => undefined);
			if (account) return;
		}
		missing = true;
	}
</script>

<Page title={t().explore.title} tab="explore">
	<form role="search" onsubmit={search}>
		<Icon name="search" />
		<input
			class="field"
			type="search"
			enterkeyhint="search"
			autocapitalize="off"
			spellcheck="false"
			aria-label={t().explore.searchLabel}
			placeholder={t().explore.search}
			bind:value={query}
		/>
	</form>
	<p class="error" role="status">{missing ? t().explore.notFound : ''}</p>
	{#if account}
		<Group title={t().explore.account}>
			<div class="address"><AddressText address={account.address} /></div>
			<Fact label={t().home.balance}>{formatAmount(account.balance)} KISI</Fact>
			<Fact label={t().explore.sent}>{formatInteger(account.nonce)}</Fact>
		</Group>
	{/if}
	{#if status}
		<Tiles
			columns={3}
			tiles={[
				[formatInteger(status.height), t().explore.block],
				[formatInteger(status.waiting), t().explore.waiting],
				[formatCost(status.transferFee), t().explore.fee]
			]}
		/>
	{/if}
	{#if blocks.length > 0}
		<Group title={t().explore.latest}>
			{#each blocks as block (block.height)}
				<a class="block numeric" href="{resolve('/app/blok')}?n={block.height}">
					<Hexagon kind={block.mine ? 'm' : 'b'} size={15} />
					<b>{formatInteger(block.height)}</b>
					<span class="muted">{t().explore.transactions(block.transactions)}</span>
					<span class="small muted ago">{formatAgo(block.time, app.now)}</span>
				</a>
			{/each}
		</Group>
		{#if blocks.length === limit}
			<button class="button quiet" type="button" onclick={() => (limit += PAGE)}>
				{t().explore.more}
			</button>
		{/if}
	{:else}
		<p class="muted">{t().explore.empty}</p>
	{/if}
</Page>

<style>
	form {
		position: relative;
	}

	form > :global(svg) {
		position: absolute;
		top: 14px;
		left: 14px;
		color: var(--muted);
	}

	.field {
		padding-left: 44px;
	}

	.error:empty {
		display: none;
	}

	.address {
		padding: 12px 0;
	}

	.block {
		display: grid;
		grid-template-columns: 20px 1fr 1.2fr 1fr;
		align-items: center;
		gap: 8px;
		min-height: 45px;
		color: var(--text);
		text-decoration: none;
	}

	.block b {
		font-weight: 600;
	}

	.ago {
		text-align: right;
	}
</style>
