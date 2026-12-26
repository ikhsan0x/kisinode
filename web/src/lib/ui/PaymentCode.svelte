<script lang="ts">
	import { encode } from 'uqr';
	import logo from '#lib/assets/logo.svg';
	import { formatAmount } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';

	/** `link` is what a camera reads, see `paymentLink`. */
	let { link, amount }: { link: string; amount: string | null } = $props();

	const code = $derived(encode(link, { ecc: 'M', border: 0 }));
	const path = $derived(
		code.data
			.flatMap((row, y) => row.map((dark, x) => (dark ? `M${x} ${y}h1v1h-1z` : '')))
			.join('')
	);
</script>

<section>
	<svg viewBox="0 0 {code.size} {code.size}" role="img" aria-label={t().receive.qr}>
		<path d={path} />
	</svg>
	<p>
		<img src={logo} alt="" width="22" height="22" />
		{amount ? `${formatAmount(amount, 18)} KISI` : 'Kisinode'}
	</p>
</section>

<style>
	/* Always dark on light, because many cameras cannot read the opposite */
	section {
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 14px;
		padding: 20px 16px;
		border-radius: 16px;
		background: #fff;
		color: #0b1020;
	}

	svg {
		width: 216px;
		height: 216px;
		shape-rendering: crispEdges;
	}

	p {
		display: flex;
		align-items: center;
		gap: 8px;
		font-weight: 700;
	}
</style>
