<script lang="ts">
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, fromUnits, shortAddress, symbolOf } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { tokenOrMade } from '#lib/kit/held.ts';
	import TokenOwner from '#lib/kit/ui/TokenOwner.svelte';
	import { latest } from '#lib/latest.svelte.ts';
	import { here } from '#lib/view.ts';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
	import TokenTransfer from '#lib/ui/TokenTransfer.svelte';

	const address = $derived(page.url.searchParams.get('a') ?? '');
	const found = latest(() => tokenOrMade(address), { timed: false });
	const token = $derived(found.value);
</script>

<Page title={token?.name ?? t().token.title} back={here('')}>
	{#if token}
		<section>
			<p class="muted">{t().home.balance}</p>
			<p class="balance numeric" data-testid="token-balance">
				{formatAmount(fromUnits(BigInt(token.units), token.decimals), 8)}
				<small>{symbolOf(token)}</small>
			</p>
			<CopyButton text={address} label={shortAddress(address)} />
		</section>
		<TokenTransfer {token} />
		<TokenOwner {token} />
		<Group>
			<Row
				icon="code"
				label={t().token.contract}
				href="{here('/contracts/use')}?a={address}"
			/>
		</Group>
		<Note>{t().token.note}</Note>
	{:else if found.value === null}
		<p class="muted">{t().token.none}</p>
	{/if}
</Page>

<style>
	.balance {
		overflow-wrap: anywhere;
		font-size: 32px;
		font-weight: 700;
		line-height: 1.2;
	}

	small {
		color: var(--muted);
		font-size: 17px;
		font-weight: 600;
	}
</style>
