<script lang="ts">
	/** Random numbers on request, see kips/kip-11.md. */
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, formatCost, formatInteger } from '#lib/format.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import { randomRequest, randomState, type RandomRequest } from '#lib/services.ts';
	import { docsPath } from '#lib/docs/paths.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import AddressLink from '#lib/ui/AddressLink.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Facts from '../Facts.svelte';
	import Panel from '../Panel.svelte';
	import * as texts from '../texts/developer.ts';
	import { pick } from '../texts/index.ts';
	import Highlight from './Highlight.svelte';

	const text = $derived(pick(texts).random);
	const numbers = latest(randomState, { timed: false });

	let typed = $state('');
	let found = $state.raw<RandomRequest | null>();

	async function look(event: SubmitEvent) {
		event.preventDefault();
		const id = typed.trim();
		found = /^\d{1,30}$/.test(id) ? await randomRequest(BigInt(id)) : null;
	}

	const SAMPLE = `import {KisiVrfConsumer} from "./KisiVrfConsumer.sol";

contract Draw is KisiVrfConsumer {
  uint256 public winner;

  function ask() external payable {
    uint256 price = VRF.requestPrice(1, 300_000);
    require(msg.value == price);
    VRF.requestRandomWords{value: price}(1, 300_000, 2);
  }

  function fulfillRandomWords(uint256, uint256[] calldata words) internal override {
    winner = words[0] % 100;
  }
}`;
</script>

<div class="flow">
	<Panel title={text.title} flex="1 1 340px">
		<Facts>
			<Fact label={text.price}>{numbers.value ? `${formatCost(numbers.value.price)} KISI` : '–'}</Fact>
			<Fact label={text.waiting}>{numbers.value ? formatInteger(numbers.value.waiting) : '–'}</Fact>
		</Facts>
		<form onsubmit={look}>
			<label class="label" for="request-id">{text.lookUp}</label>
			<div>
				<input id="request-id" class="field mono" inputmode="numeric" placeholder={text.id} bind:value={typed} />
				<button class="button fit">{text.search}</button>
			</div>
		</form>
		<div role="status">
			{#if found}
				<Facts>
					<Fact label={text.requester}><AddressLink address={found.requester} /></Fact>
					<Fact label={text.block}>{formatInteger(found.height)}</Fact>
					<Fact label={text.words}>{found.words}</Fact>
					<Fact label={text.gas}>{formatInteger(found.gas)}</Fact>
					<Fact label={text.paid}>{formatAmount(found.price, 8)} KISI</Fact>
				</Facts>
			{:else if found === null}
				<p class="muted small">{text.nothing}</p>
			{/if}
		</div>
	</Panel>
	<Panel title={text.sample} flex="2 1 420px">
		{#snippet aside()}
			<a class="link" href="{docsPath(settings.language, 'spec/contracts')}#contracts-that-every-network-has" target="_blank" rel="noreferrer">{text.guide}</a>
		{/snippet}
		<!-- svelte-ignore a11y_no_noninteractive_tabindex (scrolls with the keys) -->
		<div class="scroller" role="region" aria-label={text.sample} tabindex="0">
			<pre><Highlight code={SAMPLE} /></pre>
		</div>
		<p class="small muted slot">{pick(texts).newSlot}</p>
	</Panel>
</div>

<style>
	.slot {
		margin-top: 10px;
	}

	form {
		margin-block: 14px;
	}

	form div {
		display: flex;
		gap: 8px;
	}

	form input {
		flex: 1;
		min-width: 0;
	}

	pre {
		margin: 0;
		padding: 14px 16px;
		border: 1px solid var(--line);
		border-radius: 10px;
		background: var(--ground);
		font: 400 13px/1.55 var(--mono);
		width: max-content;
		min-width: 100%;
	}
</style>
