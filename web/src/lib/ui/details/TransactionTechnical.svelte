<script lang="ts">
	import { formatInteger, shortId } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionDetails } from '#lib/node/types.ts';
	import CopyButton from '../CopyButton.svelte';
	import Fact from '../Fact.svelte';

	let { details }: { details: TransactionDetails } = $props();
</script>

{#if details.input}
	<Fact label={t().transaction.input}>
		<CopyButton
			text="0x{details.input}"
			label={t().transaction.bytes(formatInteger(details.input.length / 2))}
		/>
	</Fact>
{/if}
<Fact label={t().transaction.nonce}>{formatInteger(details.nonce)}</Fact>
<Fact label={t().block.size}>{t().transaction.bytes(formatInteger(details.bytes))}</Fact>
{#if details.slot !== null}
	<Fact label={t().block.slot}>{formatInteger(details.slot)}</Fact>
{/if}
<Fact label={t().transaction.chain}>{details.chainId}</Fact>
<Fact label={t().block.signedWith}>
	{details.inSession ? t().transaction.sessionKey : 'ML-DSA-44'}
</Fact>
{#if details.signature}
	<Fact label={t().transaction.signature}>
		<CopyButton text={details.signature} label={shortId(details.signature)} />
	</Fact>
{/if}
{#if details.publicKey}
	<Fact label={t().transaction.publicKey}>
		<CopyButton text={details.publicKey} label={shortId(details.publicKey)} />
	</Fact>
{/if}
