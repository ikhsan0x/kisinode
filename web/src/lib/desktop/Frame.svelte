<script lang="ts">
	/** Menu, title, search and status around every page of the desktop website. */
	import type { Snippet } from 'svelte';
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import logo from '#lib/assets/logo.svg';
	import { formatGwei, formatInteger, nameOf } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import WaitingCount from '#lib/kit/ui/shared/WaitingCount.svelte';
	import { latest } from '#lib/latest.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import type { IconName } from '#lib/ui/icons.ts';
	import { isRunning } from '#lib/validator.ts';
	import { here, other, type Path } from '#lib/view.ts';
	import Palette from './Palette.svelte';
	import { shell } from './shell.svelte.ts';
	import * as texts from './texts/frame.ts';
	import { pick } from './texts/index.ts';

	let { children }: { children: Snippet } = $props();

	const text = $derived(pick(texts));
	const menu = $derived(pick(common).menu);
	const status = $derived(app.status);

	interface Item {
		name: string;
		icon: IconName;
		path: Path;
		/** Other pages that belong to it. Anything below them does too. */
		also?: Path[];
	}
	const groups = $derived<{ name?: string; items: Item[] }[]>([
		{ items: [{ name: text.overview, icon: 'grid', path: '' }] },
		{
			name: text.money,
			items: [
				{
					name: text.wallet,
					icon: 'coin',
					path: '/send',
					also: ['/receive', '/history', '/token', '/settings/contacts', '/names']
				},
				{ name: menu.shared, icon: 'people', path: '/shared' },
				{ name: text.staking, icon: 'shield', path: '/stake', also: ['/validator'] }
			]
		},
		{
			name: text.build,
			items: [
				{ name: menu.tokens, icon: 'node', path: '/tokens' },
				{ name: menu.proofs, icon: 'file', path: '/proofs' },
				{ name: text.contracts, icon: 'code', path: '/contracts' },
				{ name: text.developer, icon: 'terminal', path: '/developer' }
			]
		},
		{
			name: text.chain,
			items: [
				{
					name: text.explorer,
					icon: 'search',
					path: '/explore',
					also: ['/block', '/transaction', '/address']
				},
				{ name: text.network, icon: 'globe', path: '/node', also: ['/map'] }
			]
		},
		{
			name: text.device,
			items: [
				{
					name: text.security,
					icon: 'lock',
					path: '/settings/security',
					also: ['/settings/phrase', '/settings/sessions', '/settings/sites']
				},
				{ name: text.settings, icon: 'settings', path: '/settings' }
			]
		}
	]);
	/** The item whose path fits best, because `/settings` is above several of them. */
	const current = $derived.by(() => {
		const path = page.url.pathname;
		const fits = (own: Path) => path === here(own) || (own !== '' && path.startsWith(`${here(own)}/`));
		const all = groups.flatMap(({ items }) =>
			items.flatMap((item) => [item.path, ...(item.also ?? [])].map((own) => ({ item, own })))
		);
		const fitting = all.filter(({ own }) => fits(own));
		return fitting.sort((a, b) => b.own.length - a.own.length).at(0)?.item.path;
	});

	const newest = latest(() => app.call('blocks', Number.MAX_SAFE_INTEGER, 1), { timed: false });
	const nextSlot = $derived.by(() => {
		if (!status) return 0;
		const { startTime, slotSeconds } = status;
		return Math.max(1, Math.ceil(slotSeconds - ((app.now - startTime) % slotSeconds)));
	});

	let copied = $state(false);
	async function copy() {
		await navigator.clipboard.writeText(app.address);
		copied = true;
		setTimeout(() => (copied = false), 1_500);
	}

	function shortcut(event: KeyboardEvent) {
		if (event.key.toLowerCase() !== 'k' || !(event.ctrlKey || event.metaKey)) return;
		event.preventDefault();
		shell.searching = !shell.searching;
	}
</script>

<svelte:window onkeydown={shortcut} />

<div class="desktop frame">
	<nav aria-label={text.menu}>
		<a class="brand" href={here('')}><img src={logo} alt="" width="30" height="30" /><span>Kisinode</span></a>
		{#each groups as { name, items }, i (i)}
			<div class="group">
				{#if name}<p>{name}</p>{/if}
				{#each items as { name, icon, path } (path)}
					<a href={here(path)} title={name} aria-current={path === current ? 'page' : undefined}>
						<Icon name={icon} width={1.8} /><span>{name}</span>
						{#if path === '/shared' && app.kit}<WaitingCount />{/if}
					</a>
				{/each}
			</div>
		{/each}
		<a
			class="mobile"
			href={other(page.url)}
			title={text.mobile}
			onclick={() => settings.set({ view: 'mobile' })}
		>
			<Icon name="swap" size={18} width={1.8} /><span>{text.mobile}</span>
		</a>
	</nav>

	<div class="side">
		<header>
			{#if shell.back}
				<a class="back" href={shell.back} aria-label={t().common.back}><Icon name="back" size={22} /></a>
			{/if}
			<h1>{shell.title}</h1>
			<button class="search" type="button" onclick={() => (shell.searching = true)}>
				<Icon name="search" size={18} width={1.8} />
				<span>{text.search}</span>
				<kbd>Ctrl K</kbd>
			</button>
			<button
				class="account"
				type="button"
				title={text.copyAddress}
				aria-label="{text.copyAddress}: {nameOf(app.address)}"
				onclick={copy}
			>
				<img src={logo} alt="" width="18" height="18" />
				<span>{copied ? t().common.copied : nameOf(app.address)}</span>
			</button>
			<!-- Outside of the button, whose name would hide it. It has to be there before the text -->
			<span class="hidden" role="status">{copied ? t().common.copied : ''}</span>
		</header>

		<main>
			{#if app.outdated}
				<section class="panel notice" role="status">
					<p>{t().start.outdated}</p>
					<button class="button fit small" type="button" onclick={() => location.reload()}>
						{t().start.reload}
					</button>
				</section>
			{/if}
			{#if app.storageFailed}<p class="panel error">{t().home.storageFailed}</p>{/if}
			{@render children()}
		</main>

		<footer class="numeric">
			{#if status}
				<a href={here('/node')}>
					<span class={['dot', { busy: status.syncing || !status.peers }]}></span>
					{#if status.syncing}
						{text.catchingUp}
					{:else if !status.peers}
						{text.alone}
					{:else if isRunning(status.validator)}
						{text.validates}
					{:else}
						{text.synced}
					{/if}
				</a>
				<span>{text.block(formatInteger(status.height))}</span>
				<span>{text.peers(status.peers)}</span>
				<span>{text.nextSlot(nextSlot)}</span>
				{#if newest.value?.[0]}<span>{text.baseFee(formatGwei(newest.value[0].baseFee))}</span>{/if}
				<span class="end">{text.testNetwork(status.chainId)}</span>
			{/if}
		</footer>
	</div>
</div>

{#if shell.searching}<Palette onclose={() => (shell.searching = false)} />{/if}

<style>
	.frame {
		display: flex;
		min-height: 100dvh;
	}

	nav {
		position: sticky;
		top: 0;
		flex: none;
		display: flex;
		flex-direction: column;
		gap: 18px;
		width: 224px;
		height: 100dvh;
		padding: 18px 12px 12px;
		overflow-y: auto;
		border-right: 1px solid var(--line);
		background: var(--side);
	}

	.brand {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 0 8px 4px;
		color: var(--text);
		font-size: 18px;
		font-weight: 700;
		text-decoration: none;
	}

	.group {
		display: flex;
		flex-direction: column;
		gap: 2px;
	}

	.group p {
		padding: 0 12px 4px;
		color: var(--muted);
		font-size: 12px;
	}

	.group a {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 40px;
		padding: 0 12px;
		border-radius: 10px;
		color: var(--muted);
		font-weight: 500;
		text-decoration: none;
	}

	.group a:hover {
		color: var(--text);
	}

	[aria-current] {
		background: var(--cell);
		color: var(--text) !important;
		font-weight: 600 !important;
	}

	[aria-current] :global(svg) {
		color: var(--accent);
	}

	.mobile {
		display: flex;
		align-items: center;
		gap: 10px;
		margin-top: auto;
		padding: 10px 12px;
		color: var(--muted);
		font-size: 13px;
		text-decoration: none;
	}

	.mobile:hover {
		color: var(--text);
	}

	.side {
		flex: 1;
		display: flex;
		flex-direction: column;
		min-width: 0;
	}

	header {
		position: sticky;
		top: 0;
		z-index: 2;
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 76px;
		padding: 16px 28px;
		border-bottom: 1px solid var(--line);
		background: var(--ground);
	}

	h1 {
		flex: 1;
		overflow: hidden;
		font-size: 22px;
		font-weight: 700;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.back {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 40px;
		height: 40px;
		margin-left: -10px;
		color: var(--text);
	}

	.search,
	.account {
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 42px;
		border: 1px solid var(--line);
		border-radius: 10px;
		background: var(--panel);
	}

	.search {
		flex: 0 1 460px;
		min-width: 0;
		padding: 0 8px 0 14px;
		color: var(--muted);
		font-size: 14px;
		text-align: left;
	}

	.search span {
		flex: 1;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.account {
		flex: none;
		padding: 0 14px;
		font: 500 14px var(--mono);
	}

	.search:hover,
	.account:hover {
		border-color: var(--edge);
	}

	.hidden {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
	}

	main {
		flex: 1;
		display: flex;
		flex-direction: column;
		gap: 16px;
		width: 100%;
		max-width: 1500px;
		padding: 20px 28px 28px;
	}

	.notice {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
	}

	footer {
		position: sticky;
		bottom: 0;
		z-index: 1;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px 24px;
		min-height: 37px;
		padding: 8px 28px;
		border-top: 1px solid var(--line);
		background: var(--side);
		color: var(--muted);
		font-size: 13px;
	}

	footer a {
		display: flex;
		align-items: center;
		gap: 8px;
		color: var(--text);
		text-decoration: none;
	}

	.dot {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: var(--block);
	}

	.busy {
		background: var(--edge);
	}

	.end {
		margin-left: auto;
	}

	/* Only the icons are left */
	@media (max-width: 1100px) {
		nav {
			width: 64px;
			padding-inline: 10px;
		}

		nav span,
		.group p {
			position: absolute;
			width: 1px;
			height: 1px;
			overflow: hidden;
			clip-path: inset(50%);
		}

		nav a {
			justify-content: center;
			padding-inline: 0 !important;
		}

		header,
		main,
		footer {
			padding-inline: 20px;
		}
	}
</style>
