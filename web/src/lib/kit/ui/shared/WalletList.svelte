<script lang="ts">
	import { pick } from '#lib/desktop/texts/index.ts';
	import { formatAmount, nameOf } from '#lib/format.ts';
	import { ownWallets } from '#lib/kit/own.svelte.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import * as texts from '#lib/kit/texts/shared.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
	import { here, isDesktop } from '#lib/view.ts';
	import KitGate from '../KitGate.svelte';
	import Section from '../Section.svelte';
	import Split from '../Split.svelte';
	import Tag from '../Tag.svelte';
	import AddWallet from './AddWallet.svelte';
	import HowItWorks from './HowItWorks.svelte';

	const text = $derived(pick(texts).list);
	const own = ownWallets();
	let adding = $state(false);
</script>

{#snippet create()}
	<a class="button fit" href={here('/shared/new')}><Icon name="plus" size={18} />{text.create}</a>
{/snippet}
{#snippet side()}<HowItWorks />{/snippet}
{#snippet add()}
	<Section rows>
		<Row icon="search" label={text.add} note={text.addNote} onclick={() => (adding = true)} />
	</Section>
{/snippet}

<Page title={pick(common).menu.shared} back={isDesktop() ? undefined : here('/more')} wide>
	<KitGate>
		{#if own.value?.length === 0}
			<Split {side}>
				<Section>
					<h2>{text.none}</h2>
					<p class="muted">{text.noneText}</p>
					{@render create()}
				</Section>
				{@render add()}
			</Split>
		{:else if own.value}
			{#if isDesktop()}
				<Section title={pick(common).menu.shared} aside={create}>
					<div class="scroller">
						<table class="table">
							<thead>
								<tr>
									<th>{pick(common).name.private}</th>
									<th>{text.people}</th>
									<th class="right">{pick(common).balance}</th>
									<th></th>
								</tr>
							</thead>
							<tbody>
								{#each own.value as { address, owners, threshold, balance, waiting } (address)}
									<tr>
										<td><a class="name" href="{here('/shared/wallet')}?w={address}">{nameOf(address)}</a></td>
										<td>{fill(text.rule, threshold, owners.length)}</td>
										<td class="right">{formatAmount(balance)} KISI</td>
										<td class="right">
											{#if waiting.length}<Tag kind="good" text={fill(text.waitsYou, waiting.length)} />{/if}
										</td>
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
				</Section>
			{:else}
				<p class="muted">{text.intro}</p>
				<Section rows>
					{#each own.value as { address, owners, threshold, balance, waiting } (address)}
						{@render line(address, fill(text.ruleShort, threshold, owners.length), balance, waiting.length)}
					{/each}
				</Section>
				{@render create()}
			{/if}
			{@render add()}
		{/if}
	</KitGate>
</Page>

{#snippet line(address: string, rule: string, balance: string, waiting: number)}
	<a class="line" href="{here('/shared/wallet')}?w={address}">
		<span class="who">
			{nameOf(address)}
			<span class="small muted">
				{rule}{#if waiting}<b>{fill(text.waitsYou, waiting)}</b>{/if}
			</span>
		</span>
		<span class="numeric">{formatAmount(balance)} KISI</span>
		<Icon name="next" size={18} />
	</a>
{/snippet}

{#if adding}<AddWallet onclose={() => (adding = false)} />{/if}

<style>
	h2 {
		font-size: 15px;
		font-weight: 600;
	}

	.line {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 56px;
		padding: 6px 0;
		color: var(--text);
		text-decoration: none;
	}

	.who {
		flex: 1;
		min-width: 0;
		overflow-wrap: anywhere;
		font-weight: 500;
	}

	.who .small {
		display: block;
		font-weight: 400;
	}

	b {
		margin-left: 8px;
		color: var(--accent);
	}

	.name {
		font-weight: 600;
	}

	.table .right {
		text-align: right;
	}
</style>
