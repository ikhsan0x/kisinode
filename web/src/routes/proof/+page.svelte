<script lang="ts">
	/** Where everybody can check a proof: without a wallet and without a node. It asks a
	 * public server about the chain, and never starts the wallet of this browser. */
	import { onMount } from 'svelte';
	import { pick } from '#lib/desktop/texts/index.ts';
	import logo from '#lib/assets/logo.svg';
	import { loadConfig } from '#lib/config.ts';
	import * as texts from '#lib/kit/texts/proofs.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import CheckView from '#lib/kit/ui/proofs/CheckView.svelte';
	import Result from '#lib/kit/ui/Result.svelte';
	import { rpc } from '#lib/rpc.ts';
	import { settings } from '#lib/settings.svelte.ts';

	const text = $derived(pick(texts));
	const other = $derived(
		pick({ en: { code: 'id', name: 'Bahasa Indonesia' }, id: { code: 'en', name: 'English' } } as const)
	);
	/** Missing while the network is looked up. */
	let network = $state.raw<{ contract?: `0x${string}`; server: string }>();
	let failed = $state(false);

	async function load() {
		failed = false;
		try {
			const config = await loadConfig();
			rpc.url = config.rpc;
			network = { contract: config.kit?.proofs, server: config.rpc ? new URL(config.rpc).host : '' };
		} catch {
			failed = true;
		}
	}

	onMount(() => {
		settings.applyTheme();
		void load();
	});
</script>

<svelte:head>
	<title>{text.list.check} · Kisinode</title>
</svelte:head>

<div class="page">
	<header>
		<img src={logo} alt="" width="28" height="28" />
		<h1>{text.list.check}</h1>
		<!-- Whoever gets a certificate has no wallet, and so no settings -->
		<button type="button" lang={other.code} onclick={() => settings.set({ language: other.code })}>{other.name}</button>
	</header>
	<main class="stack">
		<div>
			<h2 class="title">{text.list.checkText}</h2>
			<p class="muted">{text.check.noWallet}</p>
		</div>
		{#if failed}
			<Result kind="unsure" title={text.check.cannot}>
				<p>{text.check.offline}</p>
				{#snippet actions()}
					<button class="button" type="button" onclick={load}>{pick(common).fail.again}</button>
				{/snippet}
			</Result>
		{:else if network?.contract}
			<CheckView contract={network.contract} server={network.server} />
		{:else if network}
			<p role="status">{text.check.noContract}</p>
		{/if}
	</main>
</div>

<style>
	.page {
		max-width: 480px;
		margin: 0 auto;
		padding: 0 16px calc(20px + env(safe-area-inset-bottom));
	}

	header {
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 56px;
	}

	h1 {
		font-size: 18px;
		font-weight: 600;
	}

	header button {
		min-height: 44px;
		margin-left: auto;
		color: var(--accent);
		font-size: 14px;
		font-weight: 500;
	}

	.title {
		margin-bottom: 6px;
	}
</style>
