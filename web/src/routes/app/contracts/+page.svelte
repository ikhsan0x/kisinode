<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import { shortAddress } from '#lib/format.ts';
	import { explain, t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import ContractsSoon from '#lib/ui/ContractsSoon.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';

	let query = $state('');
	let failure = $state('');

	/** Those with a name, then the others that the user has created. */
	const contracts = $derived.by(() => {
		const saved = settings.stored.contracts.map(({ address, name }) => ({ address, name }));
		const known = new Set(saved.map(({ address }) => address));
		const created = app.history.filter(
			({ kind, to, failed }) => kind === 'create' && to && !failed && !known.has(to)
		);
		return [...saved, ...created.map(({ to }) => ({ address: to!, name: shortAddress(to!) }))];
	});

	async function open(event: SubmitEvent) {
		event.preventDefault();
		try {
			const { address } = await app.call('readAddress', query);
			await goto(`${resolve('/app/contracts/use')}?a=${address}`);
		} catch (error) {
			failure = explain((error as Error).message);
		}
	}
</script>

<Page title={t().contracts.title} back={resolve('/app')}>
	<p class="muted">{t().contracts.intro}</p>
	<ContractsSoon />
	<Group>
		<Row
			icon="coin"
			label={t().contracts.newToken}
			note={t().contracts.newTokenNote}
			href={resolve('/app/contracts/token')}
		/>
		<Row
			icon="code"
			label={t().contracts.deploy}
			note={t().contracts.deployNote}
			href={resolve('/app/contracts/deploy')}
		/>
	</Group>
	<form onsubmit={open}>
		<label class="label" for="contract">{t().contracts.open}</label>
		<div class="search">
			<input
				id="contract"
				class="field"
				autocomplete="off"
				autocapitalize="off"
				spellcheck="false"
				placeholder={t().contracts.addressPlaceholder}
				required
				bind:value={query}
			/>
			<button class="button quiet" aria-label={t().contracts.open}><Icon name="next" /></button>
		</div>
		{#if failure}<p class="small error" role="alert">{failure}</p>{/if}
	</form>
	{#if contracts.length > 0}
		<Group title={t().contracts.yours}>
			{#each contracts as { address, name } (address)}
				<Row
					label={name}
					value={name.includes('…') ? undefined : shortAddress(address)}
					href="{resolve('/app/contracts/use')}?a={address}"
				/>
			{/each}
		</Group>
	{/if}
</Page>

<style>
	.search {
		display: flex;
		gap: 8px;
	}

	.search .button {
		flex: none;
		width: 48px;
		padding: 0;
	}
</style>
