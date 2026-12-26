<script lang="ts">
	import { explainLog } from '#lib/abi.ts';
	import { shortId } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { TransactionDetails } from '#lib/node/types.ts';
	import AddressLink from '../AddressLink.svelte';
	import CopyButton from '../CopyButton.svelte';

	let { details }: { details: TransactionDetails } = $props();
</script>

{#each details.logs as log, i (i)}
	{#await explainLog(log) then event}
		<div class="event">
			<p>
				<b>{event?.name ?? t().transaction.unknownEvent}</b>
				<span class="muted"><AddressLink address={log.address} /></span>
			</p>
			{#if event}
				{#each event.args as { name, text } (name)}
					<p class="small"><span class="muted">{name}</span> {text}</p>
				{/each}
			{:else}
				<CopyButton
					text={[...log.topics, log.data].join('\n')}
					label={shortId(log.topics[0] ?? log.data)}
				/>
			{/if}
		</div>
	{/await}
{/each}

<style>
	.event {
		padding: 9px 0;
	}

	.event p {
		overflow-wrap: anywhere;
	}

	b {
		font-weight: 600;
	}
</style>
