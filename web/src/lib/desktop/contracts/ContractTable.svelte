<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { ownContracts } from '#lib/contracts.ts';
	import { formatAgo, shortAddress } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import { here } from '#lib/view.ts';
	import * as texts from '../texts/contracts.ts';
	import { pick } from '../texts/index.ts';

	const text = $derived(pick(texts));
	const contracts = $derived(ownContracts());
	const saved = $derived(new Set(settings.stored.contracts.map(({ address }) => address)));
	let removing = $state.raw<{ address: string; name: string }>();

	const accounts = latest(
		async () => {
			const all = contracts.map(({ address }) => app.call('account', address));
			return new Map((await Promise.all(all)).map((account) => [account.address, account]));
		},
		{ timed: false }
	);

	function kindOf(address: string): string {
		const account = accounts.value?.get(address);
		if (!account) return '';
		if (account.codeBytes === null) return text.kinds.none;
		return account.token ? text.kinds.token : text.kinds.contract;
	}

	/** Unix time, or `null` if it waits for its block. */
	const lastCall = (address: string) =>
		app.history.find(({ to, steps }) => to === address || steps.some((step) => step.to === address))?.time;
</script>

<div class="scroller">
	<table class="table">
		<thead>
			<tr>
				<th scope="col">{text.contract}</th>
				<th scope="col">{text.address}</th>
				<th scope="col">{text.kind}</th>
				<th scope="col">{text.lastCall}</th>
				<th scope="col"><span class="hidden">{text.removeNow}</span></th>
			</tr>
		</thead>
		<tbody>
			{#each contracts as { address, name } (address)}
				{const time = $derived(lastCall(address))}
				<tr>
					<th scope="row"><a href="{here('/contracts/use')}?a={address}">{name}</a></th>
					<td class="mono muted">{shortAddress(accounts.value?.get(address)?.hex ?? address)}</td>
					<td>{kindOf(address)}</td>
					<td>
						{#if time}
							{formatAgo(time, app.now)}
						{:else if time === null}
							{t().transaction.pending}
						{:else}
							<span class="muted">{text.never}</span>
						{/if}
					</td>
					<td class="right">
						{#if saved.has(address)}
							<button
								type="button"
								aria-label={text.remove(name)}
								onclick={() => (removing = { address, name })}
							>
								<Icon name="trash" size={18} />
							</button>
						{/if}
					</td>
				</tr>
			{/each}
		</tbody>
	</table>
</div>

{#if removing}
	<Dialog label={text.removeTitle(removing.name)} onclose={() => (removing = undefined)}>
		<h2 class="title">{text.removeTitle(removing.name)}</h2>
		<p class="muted">{text.removeText}</p>
		<button
			class="button danger"
			type="button"
			onclick={() => {
				settings.removeContract(removing!.address);
				removing = undefined;
			}}>{text.removeNow}</button
		>
		<button class="button quiet" type="button" onclick={() => (removing = undefined)}>
			{t().common.cancel}
		</button>
	</Dialog>
{/if}

<style>
	h2 {
		font-size: 20px;
	}

	tbody a {
		color: var(--text);
	}

	td button {
		display: inline-flex;
		align-items: center;
		justify-content: flex-end;
		width: 36px;
		height: 36px;
		margin: -8px 0;
		color: var(--muted);
	}

	td button:hover {
		color: var(--text);
	}

	.hidden {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
	}
</style>
