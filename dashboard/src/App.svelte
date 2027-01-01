<script lang="ts">
	import logo from '../../web/src/lib/assets/logo.svg';
	import type { IconName } from '../../web/src/lib/ui/icons';
	import ActionDialog from './ActionDialog.svelte';
	import { node } from './api.svelte';
	import CheckIns from './CheckIns.svelte';
	import Icon from './Icon.svelte';
	import Login from './Login.svelte';
	import Now from './Now.svelte';
	import { page, PAGES, type PageName } from './page.svelte';
	import Returning from './Returning.svelte';
	import Server from './Server.svelte';
	import Settings from './Settings.svelte';
	import Setup from './Setup.svelte';
	import Stake from './Stake.svelte';
	import { settings, t } from './texts.svelte';
	import type { Action } from './types';
	import Update from './Update.svelte';
	import Vitals from './Vitals.svelte';
	import Week from './Week.svelte';

	const ICONS: Record<PageName, IconName> = {
		overview: 'home',
		stake: 'coin',
		week: 'clock',
		server: 'server',
		settings: 'settings'
	};

	let open = $state<Action['kind']>();
	const now = $derived(node.state);
	const act = (kind: Action['kind']) => (open = kind);

	$effect(() => node.start());
	$effect(() => {
		document.title = `${t().menu[page.name]} – Validator`;
	});
</script>

{#if !now}
	<header>
		<img src={logo} alt="Kisinode" width="32" height="32" />
		<button onclick={() => settings.set({ language: settings.language === 'id' ? 'en' : 'id' })}>
			{settings.language === 'id' ? 'English' : 'Indonesia'}
		</button>
	</header>
	{#if now === null}
		<Login />
	{:else}
		<p class="wait muted">{node.lost ? t().login.lost : t().connecting}</p>
	{/if}
{:else}
	<div class="shell">
		<nav aria-label={t().menu.name}>
			<p class="brand"><img src={logo} alt="" width="30" height="30" />Kisinode</p>
			<ul>
				{#each PAGES as name (name)}
					<li>
						<a href="#{name}" aria-current={page.name === name ? 'page' : undefined}>
							<Icon name={ICONS[name]} size={21} /><span>{t().menu[name]}</span>
						</a>
					</li>
				{/each}
			</ul>
			<button class="out" onclick={() => node.logout()}><Icon name="lock" size={19} />{t().logout}</button>
		</nav>
		<main>
			{#if node.stillOpen}<p class="lost" role="alert">{t().stillOpen}</p>{/if}
			{#if node.lost}<p class="lost" role="alert">{t().lost}</p>{/if}
			<h1>{t().menu[page.name]}</h1>
			{#if page.name === 'overview'}
				{#if now.machine}<Vitals machine={now.machine} />{/if}
				<div class={{ columns: now.validator }}>
					<section class="panel now">
						<Now state={now} onact={act} />
						<Update state={now} />
					</section>
					{#if now.validator}
						<section class="panel"><Stake state={now} validator={now.validator} short onact={act} /></section>
					{/if}
				</div>
				{#if now.validator}
					<section class="panel"><Week staking={now.staking} now={now.now} uptime={node.uptime} /></section>
				{:else if now.phase === 'none' && now.wallet}
					<section class="panel"><Setup state={now} wallet={now.wallet} onregister={() => act('register')} /></section>
				{/if}
			{:else if page.name === 'stake'}
				{#if now.validator}
					<div class="columns">
						<section class="panel"><Stake state={now} validator={now.validator} onact={act} /></section>
						<section class="panel"><Returning state={now} onclaim={() => act('claim')} /></section>
					</div>
				{:else if now.wallet}
					<section class="panel"><Setup state={now} wallet={now.wallet} onregister={() => act('register')} /></section>
				{:else}
					<p>{t().noWallet.text}</p>
				{/if}
			{:else if page.name === 'week'}
				<CheckIns state={now} />
			{:else if page.name === 'server'}
				<Server state={now} />
			{:else}
				<Settings state={now} />
			{/if}
		</main>
	</div>
	{#if open}
		<ActionDialog kind={open} state={now} onclose={() => (open = undefined)} />
	{/if}
{/if}

<style>
	header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 14px 20px;
	}

	header button {
		min-height: 44px;
	}

	.wait {
		margin: 20vh auto;
		text-align: center;
	}

	.lost {
		max-width: none;
		padding: 12px 16px;
		border-radius: 10px;
		background: var(--cell);
	}

	main {
		display: flex;
		flex-direction: column;
		gap: 16px;
		max-width: 1240px;
		min-width: 0;
		padding: 28px 32px 48px;
	}

	h1 {
		font-size: 26px;
		line-height: 1.2;
	}

	.now {
		display: flex;
		flex-direction: column;
		gap: 18px;
	}

	.shell {
		display: grid;
		grid-template-columns: 232px minmax(0, 1fr);
		min-height: 100dvh;
	}

	nav {
		position: sticky;
		top: 0;
		display: flex;
		flex-direction: column;
		height: 100dvh;
		padding: 24px 14px 18px;
		border-right: 1px solid var(--line);
	}

	.brand {
		display: flex;
		align-items: center;
		gap: 10px;
		margin: 0 10px 24px;
		font-size: 18px;
		font-weight: 700;
	}

	nav a,
	.out {
		display: flex;
		align-items: center;
		gap: 12px;
		width: 100%;
		min-height: 46px;
		padding: 0 12px;
		border-radius: 10px;
		color: var(--muted);
		text-decoration: none;
	}

	nav a:hover,
	.out:hover {
		color: var(--text);
	}

	nav a[aria-current] {
		background: var(--cell);
		color: var(--text);
		font-weight: 650;
	}

	nav a[aria-current] :global(svg) {
		color: var(--accent);
	}

	.out {
		margin-top: auto;
	}

	/* The menu moves to the bottom, where a thumb reaches it */
	@media (max-width: 880px) {
		.shell {
			display: block;
		}

		main {
			padding: 18px 14px calc(88px + env(safe-area-inset-bottom));
			gap: 12px;
		}

		nav {
			inset: auto 0 0;
			position: fixed;
			z-index: 1;
			height: auto;
			padding: 4px 4px calc(4px + env(safe-area-inset-bottom));
			border-top: 1px solid var(--line);
			border-right: 0;
			background: var(--ground);
		}

		.brand,
		.out {
			display: none;
		}

		nav ul {
			display: grid;
			grid-template-columns: repeat(5, minmax(0, 1fr));
		}

		nav a {
			flex-direction: column;
			justify-content: center;
			gap: 3px;
			min-height: 54px;
			padding: 0 2px;
			font-size: 12px;
			line-height: 1.2;
		}

		nav a[aria-current] {
			background: none;
			color: var(--accent);
		}

		nav span {
			max-width: 100%;
			overflow: hidden;
			text-overflow: ellipsis;
			white-space: nowrap;
		}
	}
</style>
