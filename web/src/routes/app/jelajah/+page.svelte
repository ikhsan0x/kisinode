<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import {
		formatAgo,
		formatClock,
		formatCost,
		formatDecimal,
		formatGwei,
		formatInteger,
		formatPercent
	} from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import Bars from '#lib/ui/Bars.svelte';
	import BlockRow from '#lib/ui/BlockRow.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Tiles from '#lib/ui/Tiles.svelte';
	import TransferRow from '#lib/ui/TransferRow.svelte';

	const ROWS = 6;
	const MINUTES = 30;
	/** Blocks for the average size. */
	const MEASURED = 10;

	let query = $state('');
	let missing = $state(false);

	const status = $derived(app.status);
	const activity = latest(() => app.call('activity', MINUTES));
	const blocks = latest(() => app.call('blocks', Number.MAX_SAFE_INTEGER, MEASURED));
	const transactions = latest(() => app.call('transactions', undefined, ROWS));

	const tps = $derived(activity.value ? activity.value.transactions / activity.value.window : 0);
	const fullness = $derived.by(() => {
		const sizes = (blocks.value ?? []).map(({ bytes }) => bytes);
		const total = sizes.reduce((sum, size) => sum + size, 0);
		return sizes.length && status ? total / sizes.length / status.maxBlockLen : 0;
	});

	async function search(event: SubmitEvent) {
		event.preventDefault();
		missing = false;
		const text = query.trim().toLowerCase();
		if (/^[\d.,]+$/.test(text)) {
			const height = Number(text.replace(/[.,]/g, ''));
			if (await app.call('block', height)) return goto(`${resolve('/app/blok')}?n=${height}`);
		} else if (/^[0-9a-f]{64}$/.test(text)) {
			if (await app.call('transaction', text)) return goto(`${resolve('/app/transaksi')}?id=${text}`);
			const all = await app.call('blocks', Number.MAX_SAFE_INTEGER, Number.MAX_SAFE_INTEGER);
			const block = all.find(({ id }) => id === text);
			if (block) return goto(`${resolve('/app/blok')}?n=${block.height}`);
		} else {
			const account = await app.call('account', text).catch(() => undefined);
			if (account) return goto(`${resolve('/app/alamat')}?a=${account.address}`);
		}
		missing = true;
	}

	/** Start of the minute with this index in the chart. */
	const minute = (index: number) =>
		formatClock((Math.floor(app.now / 60) - (MINUTES - 1 - index)) * 60);
</script>

{#snippet all(href: string)}<a class="all" {href}>{t().common.all}</a>{/snippet}

<Page title={t().explore.title} tab="explore" wide>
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
	{#if status && activity.value}
		<Tiles
			columns={2}
			tiles={[
				{
					label: 'TPS',
					value: formatDecimal(tps, 2),
					note: t().explore.peak(formatDecimal(activity.value.peak / status.slotSeconds, 2))
				},
				{
					label: t().explore.gasPrice,
					value: formatGwei(activity.value.medianGasPrice),
					note: t().explore.transferFee(formatCost(status.transferFee))
				},
				{
					label: t().explore.latestBlock,
					value: formatInteger(status.height),
					note: status.height > 0 ? formatAgo(status.time, app.now) : undefined,
					href: resolve('/app/jelajah/blok')
				},
				{
					label: t().explore.waiting,
					value: formatInteger(status.waiting),
					note: t().explore.waitingNote
				},
				{
					label: t().explore.fullness,
					value: formatPercent(fullness),
					note: t().explore.average(MEASURED)
				},
				{
					label: t().validator.title,
					value: formatInteger(activity.value.validators),
					note: t().explore.seeValidators,
					href: resolve('/app/validator')
				}
			]}
		/>
		<Bars
			title={t().explore.perMinute}
			values={activity.value.minutes}
			name={minute}
			describe={t().explore.transactions}
			summary={t().explore.inMinutes(
				formatInteger(activity.value.minutes.reduce((sum, count) => sum + count, 0)),
				MINUTES
			)}
		/>
	{/if}
	{#if blocks.value?.length}
		<div class="columns">
			<Group title={t().explore.latestBlocks}>
				{#snippet aside()}{@render all(resolve('/app/jelajah/blok'))}{/snippet}
				{#each blocks.value.slice(0, ROWS) as block (block.height)}
					<BlockRow {block} />
				{/each}
			</Group>
			<Group title={t().explore.latestTransactions}>
				{#snippet aside()}{@render all(resolve('/app/jelajah/transaksi'))}{/snippet}
				{#each transactions.value ?? [] as tx (tx.id)}
					<TransferRow {tx} />
				{/each}
			</Group>
		</div>
	{:else if blocks.value}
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

	.columns {
		display: grid;
		gap: 14px 24px;
	}

	/* Without it, long rows would make a column wider than its share */
	.columns > :global(*) {
		min-width: 0;
	}

	@media (min-width: 860px) {
		.columns {
			grid-template-columns: 1fr 1fr;
		}
	}
</style>
