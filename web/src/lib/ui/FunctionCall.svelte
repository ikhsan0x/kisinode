<script lang="ts">
	import { explainCall, signatureOf, wordsOf } from '#lib/abi.ts';
	import { formatInteger, formatToken } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionDetails } from '#lib/node/types.ts';
	import AddressLink from './AddressLink.svelte';
	import CopyButton from './CopyButton.svelte';

	/** What a transaction asks a contract to do. */
	let { tx }: { tx: TransactionDetails } = $props();

	let raw = $state(false);
	const call = $derived(explainCall(tx.to, tx.input));
	/** The same number with the decimals of the token, if it is one that has moved. */
	const inTokens = (text: string) => tx.tokens.find(({ units }) => BigInt(units) === BigInt(text));
</script>

{#snippet bytes()}
	<div class="line">
		<span class="small muted">{t().call.selector}</span>
		<span class="mono">0x{tx.input.slice(0, 8)}</span>
	</div>
	{#each wordsOf(tx.input) as word, i (i)}
		<div class="line">
			<span class="small muted">[{i}]</span>
			<span class="mono">{word}</span>
		</div>
	{/each}
	<CopyButton text="0x{tx.input}" label={t().transaction.bytes(formatInteger(tx.input.length / 2))} />
{/snippet}

{#await call then call}
	<section>
		<div class="head">
			<h2>{t().call.title}</h2>
			{#if call}
				<div class="views">
					<button type="button" aria-pressed={!raw} onclick={() => (raw = false)}>
						{t().call.decoded}
					</button>
					<button type="button" aria-pressed={raw} onclick={() => (raw = true)}>
						{t().call.raw}
					</button>
				</div>
			{/if}
		</div>
		<div class="rows" data-testid="call">
			{#if call}
				<p class="line mono"><b>{call.item.name}</b>{signatureOf(call.item).slice(call.item.name.length)}</p>
			{/if}
			{#if call && !raw}
				{#each call.args as { name, type, text }, i (i)}
					<div class="line">
						<span class="small"><b>{name}</b> <span class="muted mono">{type}</span></span>
						<span class="value numeric">
							{#if type === 'address'}
								<AddressLink address={text} copy />
							{:else}
								{text}
								{#if type === 'uint256' && inTokens(text)}
									<span class="muted">({formatToken(inTokens(text)!, 18)})</span>
								{/if}
							{/if}
						</span>
					</div>
				{:else}
					<p class="line muted">{t().call.noArguments}</p>
				{/each}
			{:else}
				{@render bytes()}
			{/if}
		</div>
		<p class="small muted note">
			{!call ? t().call.unknown : call.known ? t().call.known : t().call.guessed}
		</p>
	</section>
{/await}

<style>
	.head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		min-height: 38px;
	}

	h2 {
		color: var(--muted);
		font-size: 14px;
		font-weight: 600;
	}

	.views {
		display: flex;
		gap: 2px;
		padding: 2px;
		border-radius: 9px;
		background: var(--cell);
	}

	.views button {
		position: relative;
		min-height: 28px;
		padding: 0 11px;
		border-radius: 7px;
		color: var(--muted);
		font-size: 13px;
	}

	/* Large enough for a finger, without looking like it */
	.views button::after {
		content: '';
		position: absolute;
		inset: -8px 0;
	}

	.views [aria-pressed='true'] {
		background: var(--panel);
		color: var(--text);
		font-weight: 600;
	}

	.rows {
		padding: 0 14px;
		border-radius: 12px;
		background: var(--panel);
	}

	.rows > :global(* + *) {
		border-top: 1px solid var(--line);
	}

	.line {
		display: flex;
		flex-direction: column;
		gap: 2px;
		padding: 9px 0;
		overflow-wrap: anywhere;
	}

	p.line {
		display: block;
	}

	.value {
		font-weight: 500;
	}

	b {
		font-weight: 600;
	}

	.note {
		margin-top: 6px;
	}
</style>
