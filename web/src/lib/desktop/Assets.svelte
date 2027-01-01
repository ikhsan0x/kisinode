<script lang="ts">
	import { createTokenPath } from '#lib/kit/paths.ts';
	/** What the wallet holds: KISI and tokens. */
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, fromUnits, shortAddress, symbolOf } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { here } from '#lib/view.ts';
	import Panel from './Panel.svelte';
	import { pick } from './texts/index.ts';
	import * as texts from './texts/wallet.ts';

	/** Runs when somebody wants to send KISI. */
	let { onsend }: { onsend: () => void } = $props();

	const text = $derived(pick(texts).assets);
	const tokens = latest(() => app.call('tokens'), { timed: false });
	const shown = (amount: string) => (settings.stored.hideBalance ? '••••••' : formatAmount(amount));
</script>

{#snippet aside()}<a class="link" href={here(createTokenPath())}>{t().contracts.newToken}</a>{/snippet}

<Panel title={text.title} {aside}>
	<div class="scroller">
		<table class="table">
			<thead>
				<tr>
					<th scope="col">{text.asset}</th>
					<th scope="col" class="right">{text.balance}</th>
					<th scope="col"><span class="hidden">{t().home.send}</span></th>
				</tr>
			</thead>
			<tbody>
				<tr>
					<th scope="row">KISI</th>
					<td class="right">{shown(app.status?.balance ?? '0')}</td>
					<td class="right">
						<button
							class="button quiet fit small"
							type="button"
							aria-label={text.sendToken('KISI')}
							onclick={onsend}>{t().home.send}</button
						>
					</td>
				</tr>
				{#each tokens.value ?? [] as { address, name, symbol, units, decimals } (address)}
					<tr>
						<th scope="row" class="token">
							<a href="{here('/address')}?a={address}">{name}</a>
							<span class="muted">{symbolOf({ symbol, address })}</span><br />
							<span class="small muted">{t().history.token(shortAddress(address))}</span>
						</th>
						<td class="right">{shown(fromUnits(BigInt(units), decimals))}</td>
						<td class="right">
							<a
								class="button quiet fit small"
								href="{here('/token')}?a={address}"
								aria-label={text.sendToken(symbol)}>{t().home.send}</a
							>
						</td>
					</tr>
				{/each}
			</tbody>
		</table>
	</div>
</Panel>

<style>
	.token {
		overflow-wrap: anywhere;
	}

	.token a {
		color: inherit;
	}

	.button {
		text-decoration: none !important;
	}

	.hidden {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
	}
</style>
