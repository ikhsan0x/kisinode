<script lang="ts">
	import { signatureOf } from '#lib/abi.ts';
	import { formatAmount, nameOf } from '#lib/format.ts';
	import Execute from '#lib/ui/Execute.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Panel from '../Panel.svelte';
	import * as texts from '../texts/contracts.ts';
	import { pick } from '../texts/index.ts';
	import { batch } from './batch.svelte.ts';

	const text = $derived(pick(texts));
	let sending = $state(false);
</script>

{#snippet list()}
	<ol>
		{#each batch.calls as collected (collected)}
			{const { item, call } = collected}
			<li>
				<span class="what">
					<span class="mono" title={signatureOf(item)}>{item.name}({collected.texts.join(', ')})</span>
					<span class="muted small">
						{nameOf(call.to!)}{#if call.value !== '0'}, {formatAmount(call.value!, 18)} KISI{/if}
					</span>
				</span>
				{#if !sending}
					<button type="button" aria-label={text.take(item.name)} onclick={() => batch.remove(collected)}>
						<Icon name="close" size={16} />
					</button>
				{/if}
			</li>
		{/each}
	</ol>
{/snippet}

<Panel title={text.batch(batch.calls.length)}>
	{#snippet aside()}
		<button class="link" type="button" onclick={() => batch.clear()}>{text.clear}</button>
	{/snippet}
	{@render list()}
	<div class="end">
		<button class="button fit" type="button" onclick={() => (sending = true)}>{text.batchSend}</button>
		<p class="muted small">{text.batchNote}</p>
	</div>
</Panel>

{#if sending}
	<Execute
		title={text.batchTitle}
		submit={text.batchSend}
		steps={batch.calls.map(({ call }) => call)}
		abi={batch.calls.flatMap(({ abi }) => abi)}
		returns
		onclose={() => (sending = false)}
		onsent={async () => batch.clear()}
	>
		<div class="card">{@render list()}</div>
	</Execute>
{/if}

<style>
	li {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 8px 0;
	}

	li + li {
		border-top: 1px solid var(--line);
	}

	.what {
		flex: 1;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.what .small {
		display: block;
	}

	li button {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 36px;
		height: 36px;
		color: var(--muted);
	}

	li button:hover {
		color: var(--text);
	}

	.end {
		display: flex;
		align-items: center;
		gap: 16px;
		margin-top: 12px;
	}

	.end .button {
		flex: none;
	}

	.card {
		padding-block: 4px;
	}
</style>
