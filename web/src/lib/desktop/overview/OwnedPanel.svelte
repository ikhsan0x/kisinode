<script lang="ts">
	import { createTokenPath } from '#lib/kit/paths.ts';
	/** Everything the user has, and where it is. */
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, fromUnits, toUnits } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import { here } from '#lib/view.ts';
	import Panel from '../Panel.svelte';
	import { pick } from '../texts/index.ts';
	import * as texts from '../texts/overview.ts';

	let { flex }: { flex?: string } = $props();

	const text = $derived(pick(texts));
	const status = $derived(app.status);
	const hidden = $derived(settings.stored.hideBalance);
	const parts = $derived([
		{ name: 'available', label: text.available, units: toUnits(status?.available ?? '0') },
		...(status?.staking
			? [
					{ name: 'staked', label: text.staked, units: toUnits(status.delegated) },
					{ name: 'unbonding', label: t().stake.unbonding, units: toUnits(status.unbonding) }
				]
			: [])
	]);
	/** What transactions that still wait are going to spend. */
	const reserved = $derived(
		status ? toUnits(status.balance) - toUnits(status.available) : 0n
	);
	const total = $derived(parts.reduce((sum, { units }) => sum + units, reserved));
	const [whole, fraction] = $derived(formatAmount(fromUnits(total)).split(settings.stored.decimal));
	/** Per thousand of everything. */
	const share = (units: bigint) => (total === 0n ? 0 : Number((units * 1000n) / total));
</script>

<Panel {flex}>
	<div class="label muted">
		{text.owned}
		<button
			type="button"
			aria-pressed={hidden}
			aria-label={hidden ? t().home.show : t().home.hide}
			onclick={() => settings.set({ hideBalance: !hidden })}
		>
			<Icon name="eye" size={18} width={1.8} />
		</button>
	</div>
	<p class="total numeric" data-testid="owned">
		<span class="number">
			{#if hidden}••••••{:else}{whole}{#if fraction}<span class="muted">{settings.stored.decimal}{fraction}</span>{/if}{/if}
		</span>
		<span class="unit muted">KISI</span>
	</p>
	<div class="bar" aria-hidden="true">
		{#each parts as { name, units } (name)}
			{#if units > 0n && !hidden}<span class={name} style:flex-grow={share(units)}></span>{/if}
		{/each}
	</div>
	<ul class="numeric">
		{#each parts as { name, label, units } (name)}
			<li>
				<span class={['mark', name]}></span>
				<span class="muted">{label}</span>
				<b>{hidden ? '••••' : formatAmount(fromUnits(units))}</b>
			</li>
		{/each}
	</ul>
	{#if reserved > 0n && !hidden}
		<p class="small muted waiting">{t().home.waiting(formatAmount(fromUnits(reserved)))}</p>
	{/if}
	<nav aria-label={text.owned}>
		{#if status?.syncing}
			<button class="button fit" type="button" disabled>
				<Icon name="up" size={18} />{t().home.send}
			</button>
		{:else}
			<a class="button fit" href={here('/send')}><Icon name="up" size={18} />{t().home.send}</a>
		{/if}
		<a class="button quiet fit" href={here('/receive')}>
			<Icon name="down" size={18} />{t().home.receive}
		</a>
		{#if status?.staking}
			<a class="button quiet fit" href={here('/stake/delegate')}>
				<Icon name="shield" size={18} />{t().stake.delegate}
			</a>
		{/if}
		{#if status?.contracts}
			<a class="button quiet fit" href={here(createTokenPath())}>
				<Icon name="plus" size={18} />{text.createToken}
			</a>
		{/if}
	</nav>
</Panel>

<style>
	.label {
		display: flex;
		align-items: center;
		gap: 4px;
		font-size: 14px;
	}

	.label button {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 32px;
		height: 28px;
	}

	.label button:hover {
		color: var(--text);
	}

	.total {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0 10px;
	}

	.number {
		min-width: 0;
		overflow-wrap: anywhere;
		font-size: 44px;
		font-weight: 700;
		line-height: 1.1;
		letter-spacing: -0.01em;
	}

	.unit {
		font-size: 18px;
		font-weight: 600;
	}

	.bar {
		display: flex;
		gap: 3px;
		height: 10px;
		margin: 18px 0 12px;
		overflow: hidden;
		border-radius: 5px;
		background: var(--cell);
	}

	/* Even the smallest part can be seen */
	.bar span {
		flex: 0 1 0;
		min-width: 4px;
	}

	.bar:has(span) {
		background: none;
	}

	ul {
		display: flex;
		flex-wrap: wrap;
		gap: 6px 22px;
		font-size: 14px;
	}

	li {
		display: flex;
		align-items: center;
		gap: 8px;
	}

	b {
		font-weight: 600;
	}

	.mark {
		width: 10px;
		height: 10px;
		border-radius: 3px;
	}

	.available {
		background: var(--fill);
	}

	.staked {
		background: var(--mine);
	}

	.unbonding {
		background: var(--edge);
	}

	.waiting {
		margin-top: 8px;
	}

	nav {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
		margin-top: 20px;
	}
</style>
