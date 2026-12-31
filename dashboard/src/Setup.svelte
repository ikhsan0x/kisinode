<script lang="ts">
	/** The two steps to a validator, in this order. */
	import { encode } from 'uqr';
	import { formatAmount } from './format';
	import { settings, t } from './texts.svelte';
	import type { State } from './types';

	interface Props {
		state: State;
		wallet: NonNullable<State['wallet']>;
		onregister: () => void;
	}

	let { state: now, wallet, onregister }: Props = $props();

	const locale = $derived(settings.language);
	const { minStake, registrationFee } = $derived(now.staking);
	const needed = $derived(BigInt(minStake) + BigInt(registrationFee));
	const balance = $derived(BigInt(wallet.balance));
	/** Gas costs something too, so the exact sum is not enough. */
	const enough = $derived(balance > needed);
	const code = $derived(encode(wallet.address, { ecc: 'M', border: 0 }));
	const path = $derived(
		code.data.flatMap((row, y) => row.map((dark, x) => (dark ? `M${x} ${y}h1v1h-1z` : ''))).join('')
	);
	let copied = $state(false);

	async function copy() {
		// Not there without HTTPS, except on the own computer. The address can be selected
		await navigator.clipboard?.writeText(wallet.address);
		copied = true;
		setTimeout(() => (copied = false), 2_000);
	}
</script>

<ol>
	<li class={{ done: enough }}>
		<div>
			<h2>{t().setup.fund}</h2>
			<p>{t().setup.fundText(formatAmount(needed, locale), formatAmount(minStake, locale), formatAmount(registrationFee, locale))}</p>
			<p class="address"><code>{wallet.address}</code></p>
			<p class="links">
				<button class="button quiet" onclick={copy}>{copied ? t().setup.copied : t().setup.copy}</button>
				<a href="https://faucet.kevincode.space" target="_blank" rel="noreferrer">{t().setup.faucet}</a>
			</p>
			<p class="muted">
				{enough
					? t().setup.enough(formatAmount(balance, locale))
					: t().setup.has(formatAmount(balance, locale), formatAmount(needed - balance, locale))}
			</p>
		</div>
		<svg viewBox="-2 -2 {code.size + 4} {code.size + 4}" role="img" aria-label={wallet.address}>
			<path d={path} />
		</svg>
	</li>
	<li>
		<div>
			<h2>{t().setup.register}</h2>
			<p>{t().setup.registerText}</p>
			<button
				class="button"
				disabled={!enough || now.node.syncing || now.last?.state === 'waiting'}
				onclick={onregister}
			>
				{t().action.register.button}
			</button>
		</div>
	</li>
</ol>

<style>
	ol {
		counter-reset: step;
	}

	li {
		position: relative;
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		gap: 24px;
		padding: 0 0 32px 52px;
	}

	li:last-child {
		padding-bottom: 0;
	}

	li::before {
		counter-increment: step;
		content: counter(step);
		position: absolute;
		left: 0;
		top: -3px;
		display: grid;
		place-items: center;
		width: 32px;
		height: 36px;
		background: var(--cell);
		clip-path: polygon(50% 0, 100% 25%, 100% 75%, 50% 100%, 0 75%, 0 25%);
		font-weight: 700;
	}

	li.done::before {
		content: '✓';
		background: var(--block);
		color: var(--on-fill);
	}

	div {
		display: flex;
		flex: 1 1 280px;
		flex-direction: column;
		align-items: flex-start;
		gap: 12px;
		min-width: 0;
	}

	.links {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0 20px;
	}

	.address {
		overflow-wrap: anywhere;
	}

	code {
		font-size: 16px;
	}

	a {
		display: inline-block;
		padding: 11px 0;
	}

	/* Always dark on light, because many cameras cannot read the opposite */
	svg {
		width: 168px;
		height: 168px;
		border-radius: 10px;
		background: #fff;
		fill: #0b1020;
		shape-rendering: crispEdges;
	}
</style>
