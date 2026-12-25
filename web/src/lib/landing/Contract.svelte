<script lang="ts">
	import { wantsCalm, whenSeen } from './motion.ts';
	import { CHAIN_ID, RPC, readToken, type TokenFacts } from './network.ts';
	import type { LandingTexts } from './texts.ts';

	/** Real code on the left, and what the network answers about it on the right. */
	let { texts, language }: { texts: LandingTexts; language: string } = $props();

	type Part = [text: string, kind?: 'word' | 'type'];
	const code: Part[][] = [
		[['contract', 'word'], [' Token '], ['is', 'word'], [' ERC20 {']],
		[['    '], ['constructor', 'word'], ['(']],
		[['        '], ['string memory', 'type'], [' name,']],
		[['        '], ['string memory', 'type'], [' symbol,']],
		[['        '], ['uint256', 'type'], [' supply']],
		[['    ) ERC20(name, symbol) {']],
		[['        _mint(msg.sender, supply);']],
		[['    }']],
		[['}']]
	];

	let seen = $state(false);
	let token = $state<TokenFacts>();
	let quiet = $state(false);
	let copied = $state(false);

	function start() {
		seen = !wantsCalm();
		readToken().then(
			(facts) => (token = facts),
			() => (quiet = true)
		);
	}

	async function copy() {
		await navigator.clipboard.writeText(RPC);
		copied = true;
		setTimeout(() => (copied = false), 2000);
	}
</script>

<div class="pair" {@attach whenSeen(start, 0.3)}>
	<pre class={{ play: seen }}><code
			>{#each code as line, i (i)}<span class="line" style:animation-delay="{i * 70}ms"
					>{#each line as [text, kind], j (j)}<span class={kind}>{text}</span>{/each}
</span>{/each}</code
		></pre>
	<div class="facts">
		<h3>{texts.contracts.live}</h3>
		<dl aria-live="polite">
			{#if token}
				{#each [['name()', token.name], ['symbol()', token.symbol], ['totalSupply()', new Intl.NumberFormat(language).format(token.supply)]] as [name, value], i (name)}
					<div class="answer" style:animation-delay="{i * 110}ms">
						<dt>{name}</dt>
						<dd>{value}</dd>
					</div>
				{/each}
			{:else}
				<p>{quiet ? texts.contracts.quiet : texts.contracts.waiting}</p>
			{/if}
		</dl>
		<dl>
			<div>
				<dt>{texts.contracts.chain}</dt>
				<dd>{CHAIN_ID}</dd>
			</div>
			<div>
				<dt>{texts.contracts.rpc}</dt>
				<dd>
					<button type="button" aria-label="{texts.copy}: {RPC}" onclick={copy}>
						<span role="status">{copied ? texts.copied : RPC.replace('https://', '')}</span>
						<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path d="M9 9h10v11H9zM5 15V4h10" /></svg>
					</button>
				</dd>
			</div>
		</dl>
	</div>
</div>

<style>
	.pair {
		display: grid;
		grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr);
		gap: 32px 56px;
		align-items: center;
	}

	pre {
		margin: 0;
		padding: 26px;
		overflow-x: auto;
		border-radius: 16px;
		background: var(--panel);
		font-family: var(--mono);
		font-size: clamp(14px, 1.25vw, 17px);
		line-height: 1.75;
	}

	code {
		font: inherit;
	}

	.line {
		display: block;
	}

	.play .line {
		animation: line 0.45s ease-out backwards;
	}

	.word {
		color: var(--mine-text);
		font-weight: 600;
	}

	.type {
		color: var(--accent);
	}

	h3 {
		margin: 0 0 6px;
		color: var(--muted);
		font-size: 16px;
		font-weight: 600;
	}

	dl {
		min-height: 144px;
	}

	dl + dl {
		min-height: 0;
		margin-top: 18px;
	}

	dl > div {
		display: flex;
		justify-content: space-between;
		gap: 16px;
		align-items: center;
		min-height: 48px;
		border-top: 1px solid var(--line);
	}

	dt {
		color: var(--muted);
	}

	.answer dt {
		font-family: var(--mono);
	}

	dd {
		overflow-wrap: anywhere;
		font-weight: 600;
		text-align: right;
	}

	button {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		min-height: 44px;
	}

	path {
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linejoin: round;
	}

	@media (prefers-reduced-motion: no-preference) {
		.answer {
			animation: line 0.4s ease-out backwards;
		}
	}

	@keyframes line {
		from {
			opacity: 0;
			transform: translateY(8px);
		}
	}

	@media (max-width: 760px) {
		.pair {
			grid-template-columns: minmax(0, 1fr);
		}

		pre {
			padding: 18px;
		}
	}
</style>
