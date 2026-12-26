<script lang="ts">
	import { formatAmount, formatInteger, shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { kisiscan } from '#lib/kisiscan.svelte.ts';
	import type { AccountView } from '#lib/node/types.ts';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Note from '#lib/ui/Note.svelte';
	import { here } from '#lib/view.ts';
	import Facts from '../Facts.svelte';
	import * as texts from '../texts/contracts.ts';
	import { pick } from '../texts/index.ts';

	interface Props {
		account: AccountView;
		isVerified: boolean;
		/** Asks for another name or interface. */
		onedit: () => void;
	}

	let { account, isVerified, onedit }: Props = $props();
	const text = $derived(pick(texts));
</script>

<Facts>
	<Fact label={text.address}>
		<CopyButton text={account.address} label={shortAddress(account.address)} />
	</Fact>
	<Fact label={t().address.hex}>
		<CopyButton text={account.hex} label={shortAddress(account.hex)} />
	</Fact>
	<Fact label={text.source}>
		<span class={['tag', { good: isVerified }]}>{isVerified ? text.verified : text.notKnown}</span>
	</Fact>
	{#if account.token}
		<Fact label={text.tokenName}>
			<a href="{here('/token')}?a={account.address}">{account.token.name} ({account.token.symbol})</a>
		</Fact>
	{/if}
	<Fact label={text.balance}>{formatAmount(account.balance)} KISI</Fact>
	<Fact label={text.code}>{t().transaction.bytes(formatInteger(account.codeBytes ?? 0))}</Fact>
</Facts>
<div class="buttons">
	{#if kisiscan.site}
		<a
			class="button quiet fit"
			href="{kisiscan.site}/address/{account.address}"
			target="_blank"
			rel="noreferrer"
		>
			<Icon name="code" size={18} />{isVerified ? text.sourceButton : text.pageButton}
		</a>
	{/if}
	<a class="button quiet fit" href="{here('/developer')}?a={account.address}">
		<Icon name="pulse" size={18} />{text.events}
	</a>
	<button class="button quiet fit" type="button" onclick={onedit}>{t().contracts.changeAbi}</button>
</div>
{#if !isVerified}<Note>{t().contracts.trust}</Note>{/if}

<style>
	a:not(.button) {
		text-decoration: none;
	}

	a:not(.button):hover {
		text-decoration: underline;
	}

	/* Below each other in a narrow column, and in one row where there is room */
	.buttons {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
		margin: 12px 0;
	}

	.buttons .button {
		flex: 1 1 200px;
	}
</style>
