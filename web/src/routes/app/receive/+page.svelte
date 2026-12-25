<script lang="ts">
	import { resolve } from '$app/paths';
	import { encode } from 'uqr';
	import { app } from '#lib/app.svelte.ts';
	import logo from '#lib/assets/logo.svg';
	import { formatAmount, parseAmount, paymentLink, shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';

	let typed = $state('');
	let copied = $state(false);

	const amount = $derived(parseAmount(typed));
	const link = $derived(paymentLink(app.address, amount));
	const code = $derived(encode(link, { ecc: 'M', border: 0 }));
	const path = $derived(
		code.data
			.flatMap((row, y) => row.map((dark, x) => (dark ? `M${x} ${y}h1v1h-1z` : '')))
			.join('')
	);
	const canShare = 'share' in navigator;

	async function copy() {
		await navigator.clipboard.writeText(link);
		copied = true;
		setTimeout(() => (copied = false), 2000);
	}

	function share() {
		// Rejects if the user changes their mind
		navigator.share({ text: link }).catch(() => {});
	}
</script>

<Page title={t().receive.title} back={resolve('/app')}>
	<section class="code">
		<svg viewBox="0 0 {code.size} {code.size}" role="img" aria-label={t().receive.qr}>
			<path d={path} />
		</svg>
		<p>
			<img src={logo} alt="" width="22" height="22" />
			{amount ? `${formatAmount(amount, 18)} KISI` : 'Kisinode'}
		</p>
	</section>
	<section class="card">
		<h2 class="label">{t().receive.address}</h2>
		<AddressText address={app.address} />
		{#await app.call('readAddress', app.address) then { hex }}
			<p class="hex small muted">
				{t().address.hex}
				<CopyButton text={hex} label={shortAddress(hex)} />
			</p>
		{/await}
	</section>
	<div class="buttons">
		<button class="button" type="button" onclick={copy}>
			<Icon name={copied ? 'check' : 'copy'} />
			<span aria-live="polite">{copied ? t().common.copied : t().common.copy}</span>
		</button>
		{#if canShare}
			<button class="button quiet" type="button" onclick={share}>
				<Icon name="share" />{t().common.share}
			</button>
		{/if}
	</div>
	<details class="card">
		<summary>{t().receive.request}</summary>
		<label class="label" for="amount">{t().receive.requestAmount}</label>
		<input id="amount" class="field" inputmode="decimal" autocomplete="off" bind:value={typed} />
	</details>
	<Note>{t().receive.note}</Note>
</Page>

<style>
	.hex {
		display: flex;
		align-items: center;
		justify-content: space-between;
		margin: 8px 0 -10px;
	}

	/* Always dark on light, because many cameras cannot read the opposite */
	.code {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 14px;
		padding: 20px 16px;
		border-radius: 16px;
		background: #fff;
		color: #0b1020;
	}

	.code svg {
		width: 216px;
		height: 216px;
		shape-rendering: crispEdges;
	}

	.code p {
		display: flex;
		align-items: center;
		gap: 8px;
		font-weight: 700;
	}

	.buttons {
		display: flex;
		gap: 8px;
	}

	summary {
		font-weight: 500;
		cursor: pointer;
	}

	details label {
		margin-top: 12px;
	}
</style>
