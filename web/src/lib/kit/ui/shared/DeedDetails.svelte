<script lang="ts">
	/** What exactly a call of a proposal does. */
	import { explainCall } from '#lib/abi.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { formatAmount, shortAddress } from '#lib/format.ts';
	import type { Deed } from '#lib/kit/shared.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import * as texts from '#lib/kit/texts/shared.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import NewPeople from './NewPeople.svelte';
	import Payee from './Payee.svelte';

	let { deed, owners }: { deed: Deed; owners: string[] } = $props();

	const text = $derived(pick(texts));
</script>

{#if deed.kind === 'pay'}
	<div class="pay">
		<p class="big numeric" data-testid="deed">{formatAmount(deed.amount, 18)} {deed.token?.symbol ?? 'KISI'}</p>
		<p class="muted">{t().send.to}</p>
		<Payee address={deed.to} />
		{#if deed.token}
			<Fact label={text.proposal.token}>{deed.token.name}</Fact>
			<CopyButton text={deed.token.address} label={shortAddress(deed.token.address)} />
		{/if}
	</div>
{:else if deed.kind === 'people'}
	<NewPeople before={owners} after={deed.owners} />
	<Fact label={text.people.newRule}>{fill(text.list.ruleShort, deed.threshold, deed.owners.length)}</Fact>
{:else}
	<Fact label={fill(text.proposal.oddCall, '')}>
		<CopyButton text={deed.to} label={shortAddress(deed.to)} />
	</Fact>
	<Fact label={text.proposal.function}>
		{#await explainCall(deed.to, deed.input.slice(2))}
			<span class="mono">{deed.input.slice(0, 10)}</span>
		{:then call}
			<span class="mono">{call?.item.name ?? deed.input.slice(0, 10)}</span>
		{/await}
	</Fact>
	<Fact label="KISI">{formatAmount(deed.value, 18)}</Fact>
{/if}

<style>
	.pay {
		padding: 12px 0;
	}

	.big {
		overflow-wrap: anywhere;
		margin-bottom: 8px;
		font-size: 30px;
		font-weight: 700;
		line-height: 1.2;
	}
</style>
