<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, formatInteger, shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { AccountView } from '#lib/node/types.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import { primaryName } from '#lib/nameService.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { here } from '#lib/view.ts';
	import CopyButton from '../CopyButton.svelte';
	import Fact from '../Fact.svelte';

	/** `short` leaves out the balance, because it stands right next to them. */
	let { account, short = false }: { account: AccountView; short?: boolean } = $props();

	const address = $derived(account.address);
	const contact = $derived(settings.stored.contacts.find((known) => known.address === address));
	// Only from the own node, like everything about names
	const services = $derived(app.status?.services);
	const name = latest(() => (services ? primaryName(address) : Promise.resolve(null)), {
		timed: false
	});
</script>

<Fact label={t().address.hex}>
	<CopyButton text={account.hex} label={shortAddress(account.hex)} />
</Fact>
{#if account.codeBytes !== null}
	<Fact label={t().contracts.contract}>
		<a href="{here('/contracts/use')}?a={address}">
			{account.token
				? `${account.token.name} (${account.token.symbol})`
				: t().contracts.use}
		</a>
	</Fact>
{/if}
{#if !short}<Fact label={t().home.balance}>{formatAmount(account.balance)} KISI</Fact>{/if}
<!-- For a contract, the number counts something else -->
{#if account.codeBytes === null}
	<Fact label={t().explore.sent}>{formatInteger(account.nonce)}</Fact>
{/if}
{#if name.value}<Fact label={t().names.primary}>{name.value}</Fact>{/if}
{#if contact}<Fact label={t().address.contact}>{contact.name}</Fact>{/if}
{#if address === app.address}
	<Fact label={t().address.owner}><a href={here('')}>{t().address.you}</a></Fact>
{/if}
{#if account.role === 'validator'}
	<Fact label={t().node.role}>
		<a href={here('/validator')}>{t().validator.title}</a>
	</Fact>
{:else if account.role === 'faucet'}
	<Fact label={t().node.role}>{t().address.faucet}</Fact>
{:else if account.role === 'community'}
	<Fact label={t().node.role}>{t().address.community}</Fact>
{/if}

<style>
	a {
		display: inline-flex;
		align-items: center;
		min-height: 42px;
	}
</style>
