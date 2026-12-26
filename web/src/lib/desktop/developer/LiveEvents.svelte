<script lang="ts">
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import { formatInteger, nameOf } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { here } from '#lib/view.ts';
	import Panel from '../Panel.svelte';
	import * as texts from '../texts/developer.ts';
	import { pick } from '../texts/index.ts';
	import { Live, type LiveEvent } from './live.svelte.ts';

	let { url }: { url: string } = $props();

	const text = $derived(pick(texts));

	// The page of a contract leads here
	let typed = $state(page.url.searchParams.get('a') ?? '');
	/** The contract in hexadecimal, or none for all of them. */
	let target = $state.raw<{ contract?: string } | 'reading' | 'wrong'>('reading');
	let live = $state.raw<Live>();
	/** What was there when the user has stopped the list. */
	let frozen = $state.raw<LiveEvent[]>();

	const events = $derived(frozen ?? live?.events ?? []);
	const news = $derived.by(() => {
		if (!frozen) return 0;
		const seen = new Set(frozen.map(({ key }) => key));
		return (live?.events ?? []).filter(({ key }) => !seen.has(key)).length;
	});

	$effect(() => {
		const query = typed.trim();
		if (!query) {
			target = {};
			return;
		}
		let outdated = false;
		target = 'reading';
		app.call('readAddress', query).then(
			({ hex }) => !outdated && (target = { contract: hex }),
			() => !outdated && (target = 'wrong')
		);
		return () => (outdated = true);
	});

	$effect(() => {
		if (typeof target === 'string') return;
		const own = new Live(url, target.contract);
		live = own;
		frozen = undefined;
		return () => {
			own.close();
			live = undefined;
		};
	});
</script>

<Panel title={text.live} flex="3 1 520px">
	{#snippet aside()}
		<button
			class="button quiet fit small"
			type="button"
			disabled={!live}
			onclick={() => (frozen = frozen ? undefined : events)}
		>
			{frozen ? text.goOn : text.pause}{#if news > 0}&nbsp;({text.news(news)}){/if}
		</button>
	{/snippet}
	<div class="bar">
		<span class="status small" role="status">
			{#if target === 'wrong'}
				<span class="error">{t().errors.address_invalid}</span>
			{:else}
				<span class={['dot', { on: live?.state === 'live' }]}></span>
				{#if live?.state === 'live'}
					{text.connected(formatInteger(live.height ?? 0))}
				{:else}
					{live?.state === 'lost' ? text.lost : text.connecting}
				{/if}
			{/if}
		</span>
		<input
			class="field"
			type="search"
			autocomplete="off"
			spellcheck="false"
			aria-label={text.only}
			placeholder="{text.only}: {t().contracts.addressPlaceholder}"
			bind:value={typed}
		/>
	</div>
	{#if events.length > 0}
		<div class="scroller events">
			<table class="table">
				<thead>
					<tr>
						<th scope="col">{text.columns.block}</th>
						<th scope="col">{text.columns.contract}</th>
						<th scope="col">{text.columns.event}</th>
						<th scope="col">{text.columns.values}</th>
					</tr>
				</thead>
				<tbody>
					{#each events as { key, height, transaction, contract, name, values } (key)}
						<tr>
							<th scope="row"><a href="{here('/block')}?n={height}">{formatInteger(height)}</a></th>
							<td class={{ mono: nameOf(contract).includes('…') }}>
								<a href="{here('/contracts/use')}?a={contract}">{nameOf(contract)}</a>
							</td>
							<td class="mono">
								<a href="{here('/transaction')}?id={transaction}">
									{name ?? t().transaction.unknownEvent}
								</a>
							</td>
							<td class="mono muted values">{values}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{:else if live?.state === 'live'}
		<p class="muted">{text.noEvents}</p>
	{/if}
</Panel>

<style>
	.bar {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px 16px;
		margin-bottom: 14px;
	}

	.status {
		display: flex;
		align-items: center;
		gap: 8px;
		color: var(--muted);
	}

	.dot {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: var(--edge);
	}

	.on {
		background: var(--block);
	}

	.field {
		flex: 1 1 260px;
		min-height: 38px;
		font-size: 14px;
		font-weight: 400;
	}

	.events {
		max-height: 440px;
		overflow-y: auto;
	}

	table {
		min-width: 460px;
	}

	td a,
	th a {
		color: var(--text);
	}

	td:not(.values) {
		white-space: nowrap;
	}

	.values {
		width: 100%;
		overflow-wrap: anywhere;
	}
</style>
