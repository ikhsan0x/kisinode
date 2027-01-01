<script lang="ts">
	/** Proposals that the user has not decided about, on the first page of the wallet. */
	import { pick } from '#lib/desktop/texts/index.ts';
	import { nameOf } from '#lib/format.ts';
	import { ownWallets } from '#lib/kit/own.svelte.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import * as texts from '#lib/kit/texts/shared.ts';
	import Row from '#lib/ui/Row.svelte';
	import { here } from '#lib/view.ts';
	import Section from '../Section.svelte';

	const MOST = 3;
	const text = $derived(pick(common).home);
	const own = ownWallets();
	const waiting = $derived(
		(own.value ?? []).filter(({ known }) => known).flatMap(({ address, waiting }) => waiting.map(({ id, by }) => ({ address, id, by })))
	);
</script>

{#if waiting.length > 0}
	<Section title={text.waits} rows>
		{#each waiting.slice(0, MOST) as { address, id, by } (`${address}${id}`)}
			<Row
				icon="people"
				label={nameOf(address)}
				note={by ? fill(text.waitsRow, nameOf(by)) : pick(texts).list.yourTurn}
				href="{here('/shared/proposal')}?w={address}&id={id}"
			/>
		{/each}
	</Section>
{/if}
