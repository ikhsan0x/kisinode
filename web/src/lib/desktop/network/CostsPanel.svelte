<script lang="ts">
	/** What the usual things cost at this moment. */
	import { TOKEN, encodeCreate } from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, fromUnits, toUnits } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import { rpc } from '#lib/rpc.ts';
	import Fact from '#lib/ui/Fact.svelte';
	import Facts from '../Facts.svelte';
	import Panel from '../Panel.svelte';
	import { pick } from '../texts/index.ts';
	import * as texts from '../texts/network.ts';

	/** See kips/kip-3.md. */
	const SESSION_PAYMENT_GAS = 186_600n;
	/** The node tries this out, but never sends it. */
	const EXAMPLE = encodeCreate(TOKEN, ['Kopi Susu', 'KOPI', toUnits('1000000')]);

	let { flex }: { flex?: string } = $props();

	const text = $derived(pick(texts));
	const status = $derived(app.status);
	const price = latest(() => rpc.ask<string>('eth_gasPrice').catch(() => null), { timed: false });
	const token = latest(
		() => app.call('quote', [{ input: EXAMPLE }]).then(({ fee }) => fee, () => null),
		{ timed: false }
	);
	/** With more digits than elsewhere, or the cheap things would all look the same. */
	const shown = (amount: string) => `${formatAmount(amount, 6)} KISI`;
</script>

<Panel title={text.costs} {flex}>
	{#if status}
		<Facts>
			<Fact label={text.send}>{shown(status.transferFee)}</Fact>
			{#if status.sessions && price.value}
				<Fact label={text.inSession}>
					{shown(fromUnits(BigInt(price.value) * SESSION_PAYMENT_GAS))}
				</Fact>
			{/if}
			{#if status.contracts && token.value}
				<Fact label={t().contracts.newToken}>{shown(token.value)}</Fact>
			{/if}
		</Facts>
		<p class="small muted">{text.costNote}</p>
	{/if}
</Panel>
