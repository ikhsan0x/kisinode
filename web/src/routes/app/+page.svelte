<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import logo from '#lib/assets/logo.svg';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { formatAmount, fromUnits, shortAddress, toUnits } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import WaitsForYou from '#lib/kit/ui/shared/WaitsForYou.svelte';
	import { latest } from '#lib/latest.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import BackupHint from '#lib/ui/BackupHint.svelte';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import EmptyWallet from '#lib/ui/EmptyWallet.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Hexagon from '#lib/ui/Hexagon.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Lattice from '#lib/ui/Lattice.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
	import TokenRow from '#lib/ui/TokenRow.svelte';
	import TransactionRow from '#lib/ui/TransactionRow.svelte';
	import { roleOf } from '#lib/validator.ts';
	import { here } from '#lib/view.ts';

	const status = $derived(app.status);
	const hidden = $derived(settings.stored.hideBalance);
	const reserved = $derived(
		status ? fromUnits(toUnits(status.balance) - toUnits(status.available)) : '0'
	);
	const canScan = 'BarcodeDetector' in window;
	const tokens = latest(() => app.call('tokens'), { timed: false });
</script>

{#snippet header()}
	<img src={logo} alt="" width="28" height="28" />
	<h1>Kisinode</h1>
	<span class="quantum">Post Quantum</span>
	<span class="network small">{t().common.testNetwork}</span>
{/snippet}

{#snippet actions()}
	<a class="icon-button" href={here('/settings')} aria-label={t().common.settings}>
		<Icon name="settings" size={22} />
	</a>
{/snippet}

{#snippet aside()}<a class="more" href={here('/history')}>{t().common.all}</a>{/snippet}

<Page title={t().tabs.home} tab="home" {header} {actions}>
	<section>
		<div class="muted balance-label">
			{t().home.balance}
			<button
				class="icon-button"
				type="button"
				aria-pressed={hidden}
				aria-label={hidden ? t().home.show : t().home.hide}
				onclick={() => settings.set({ hideBalance: !hidden })}
			>
				<Icon name="eye" size={18} />
			</button>
		</div>
		<p class="balance numeric" data-testid="balance">
			<span>{hidden ? '••••••' : formatAmount(status?.balance ?? '0')}</span>
			<small>KISI</small>
		</p>
		{#if reserved !== '0' && !hidden}
			<p class="small muted">{t().home.waiting(formatAmount(reserved))}</p>
		{/if}
		<CopyButton text={app.address} label={shortAddress(app.address)} />
	</section>

	<nav class="actions" aria-label={t().home.send}>
		{#if status?.syncing}
			<span class="action off"><Icon name="up" size={22} />{t().home.send}</span>
		{:else}
			<a class="action primary" href={here('/send')}>
				<Icon name="up" size={22} />{t().home.send}
			</a>
		{/if}
		<a class="action" href={here('/receive')}>
			<Icon name="down" size={22} />{t().home.receive}
		</a>
		{#if canScan && !status?.syncing}
			<a class="action" href="{here('/send')}?scan=1">
				<Icon name="scan" size={22} />{t().home.scan}
			</a>
		{/if}
		<a class="action" href={here('/more')}>
			<Icon name="grid" size={22} />{pick(common).more.title}
		</a>
	</nav>

	{#if app.kit}<WaitsForYou />{/if}

	<section class="card stack">
		<a class="node" href={here('/node')}>
			<h2>
				{#if status?.syncing}
					{t().home.catchingUp}
				{:else if status?.peers}
					{t().home.nodeActive}
				{:else}
					{t().home.nodeSearching}
				{/if}
			</h2>
			<span class="muted numeric">
				{status?.syncing ? `${app.progress}%` : t().home.connected(status?.peers ?? 0)}
				<Icon name="next" size={18} />
			</span>
		</a>
		<Lattice slots={app.slots} rows={4} />
		{#if status?.syncing}
			<p class="muted">
				{status.snapshot === null ? t().home.catchingUpText : t().home.snapshotText}
			</p>
		{:else}
			<p class="legend small muted">
				<span><Hexagon kind="b" />{t().home.block}</span>
				<span><Hexagon kind="m" />{t().home.mine}</span>
				<span><Hexagon kind="-" />{t().home.emptySlot}</span>
			</p>
		{/if}
	</section>

	{#if roleOf(status?.validator)}
		<Group>
			<Row
				icon="shield"
				label={t().stake.validator}
				value={roleOf(status?.validator) ?? undefined}
				href={here('/validator/run')}
			/>
		</Group>
	{/if}

	{#if status?.staking || status?.stakingFrom}
		<Group>
			<Row
				icon="coin"
				label={t().stake.title}
				note={status.delegated === '0' ? t().stake.invite : t().stake.delegated}
				value={status.delegated === '0'
					? undefined
					: hidden
						? '••••••'
						: `${formatAmount(status.delegated)} KISI`}
				href={here('/stake')}
			/>
		</Group>
	{/if}

	{#if tokens.value?.length}
		<Group title={t().token.mine}>
			{#each tokens.value as token (token.address)}<TokenRow {token} {hidden} />{/each}
		</Group>
	{/if}

	{#if app.storageFailed}<Note>{t().home.storageFailed}</Note>{/if}
	<BackupHint />

	{#if app.history.length > 0}
		<Group title={t().home.latest} {aside}>
			{#each app.history.slice(0, 5) as tx (tx.id)}<TransactionRow {tx} />{/each}
		</Group>
	{:else if status && !status.syncing}
		<section class="card stack"><EmptyWallet /></section>
	{/if}
</Page>

<style>
	h1 {
		margin-left: 8px;
		font-size: 17px;
		font-weight: 700;
	}

	h2 {
		font-size: 15px;
		font-weight: 600;
	}

	.quantum {
		flex: none;
		margin-left: 8px;
		padding: 1px 6px;
		border: 1px solid var(--mine);
		border-radius: 6px;
		font-size: 11px;
		font-weight: 600;
		white-space: nowrap;
	}

	.network {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		margin-left: auto;
		padding: 3px 9px;
		border-radius: 7px;
		background: var(--cell);
		color: var(--muted);
	}

	@media (max-width: 350px) {
		.network {
			visibility: hidden;
		}
	}

	.network + :global(.actions) {
		margin-left: 0;
	}

	.balance-label {
		display: flex;
		align-items: center;
		font-size: 14px;
	}

	.balance-label button {
		margin: -12px 0;
		color: inherit;
	}

	.balance {
		display: flex;
		align-items: baseline;
		gap: 8px;
		font-size: 40px;
		font-weight: 700;
		line-height: 1.15;
		letter-spacing: -0.02em;
	}

	.balance span {
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.balance small {
		color: var(--muted);
		font-size: 17px;
		font-weight: 600;
		letter-spacing: 0;
	}

	.actions {
		display: flex;
		gap: 8px;
	}

	.action {
		flex: 1 1 0;
		min-width: 0;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 4px;
		min-height: 64px;
		border: 1px solid transparent;
		border-radius: 12px;
		background: var(--panel);
		color: var(--text);
		font-size: 14px;
		font-weight: 600;
		text-decoration: none;
	}

	.primary {
		background: var(--fill);
		color: var(--on-fill);
	}

	.off {
		border-color: var(--line);
		background: none;
		color: var(--muted);
	}

	.node {
		display: flex;
		align-items: center;
		justify-content: space-between;
		min-height: 44px;
		margin: -10px 0;
		color: var(--text);
		text-decoration: none;
	}

	.node span {
		display: flex;
		align-items: center;
		gap: 4px;
		font-size: 14px;
	}

	.legend {
		display: flex;
		flex-wrap: wrap;
		gap: 2px 14px;
	}

	.legend span {
		display: flex;
		align-items: center;
		gap: 5px;
	}

	.more {
		display: flex;
		align-items: center;
		min-height: 44px;
		margin: -7px 0;
		font-size: 14px;
		font-weight: 500;
		text-decoration: none;
	}
</style>
