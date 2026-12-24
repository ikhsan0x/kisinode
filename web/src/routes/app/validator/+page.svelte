<script lang="ts">
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import { formatAgo, formatAmount, formatInteger, formatPercent } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { latest } from '#lib/latest.svelte.ts';
	import AddressLink from '#lib/ui/AddressLink.svelte';
	import Hexagon from '#lib/ui/Hexagon.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Tiles from '#lib/ui/Tiles.svelte';

	const status = $derived(app.status);
	const validators = latest(() => app.call('validators'));
	const blocks = $derived((validators.value ?? []).reduce((sum, { blocks }) => sum + blocks, 0));
</script>

<Page title={t().validator.title} back={resolve('/app/jelajah')} tab="explore">
	{#if status && validators.value}
		<Tiles
			columns={2}
			tiles={[
				{
					label: t().validator.active,
					value: formatInteger(validators.value.length),
					note: t().validator.quorum(Math.floor((validators.value.length * 2) / 3) + 1)
				},
				{ label: t().validator.slot, value: t().common.seconds(status.slotSeconds) },
				{ label: t().validator.counted, value: formatInteger(blocks) },
				{
					label: t().validator.share,
					value: formatPercent(1 - status.communityPercent / 100),
					note: t().validator.shareNote(formatPercent(status.communityPercent / 100))
				}
			]}
		/>
		{#each validators.value as validator, i (validator.address)}
			<section class="card">
				<div class="head">
					<Hexagon kind="b" size={22} />
					<h2>{t().validator.number(i + 1)}</h2>
					{#if validator.missing}
						<span class="state missing small">{t().validator.missing}</span>
					{:else if validator.turn}
						<span class="state small">{t().validator.turn}</span>
					{/if}
				</div>
				<p class="address"><AddressLink address={validator.address} copy /></p>
				<dl class="numeric">
					<div>
						<dt class="small muted">{t().validator.proposed}</dt>
						<dd>
							{formatInteger(validator.blocks)}
							{#if blocks > 0}
								<span class="muted">({formatPercent(validator.blocks / blocks)})</span>
							{/if}
						</dd>
					</div>
					<div>
						<dt class="small muted">{t().validator.transactions}</dt>
						<dd>{formatInteger(validator.transactions)}</dd>
					</div>
					<div>
						<dt class="small muted">{t().validator.earned}</dt>
						<dd>{formatAmount(validator.earned)} KISI</dd>
					</div>
					<div>
						<dt class="small muted">{t().validator.lastSeen}</dt>
						<dd>
							{#if validator.lastSeen}
								<a href="{resolve('/app/blok')}?n={validator.lastSeen[0]}">
									{formatInteger(validator.lastSeen[0])}
								</a>
								<span class="muted">{formatAgo(validator.lastSeen[1], app.now)}</span>
							{:else}
								–
							{/if}
						</dd>
					</div>
				</dl>
			</section>
		{/each}
		<section class="card stack">
			<h2>{t().validator.howTitle}</h2>
			<ul class="stack">
				{#each t().validator.how as text (text)}<li>{text}</li>{/each}
			</ul>
		</section>
		<Note>{t().explore.onlyRecent}</Note>
	{/if}
</Page>

<style>
	.head {
		display: flex;
		align-items: center;
		gap: 10px;
	}

	h2 {
		font-size: 16px;
		font-weight: 600;
	}

	.state {
		margin-left: auto;
		padding: 2px 9px;
		border-radius: 7px;
		background: var(--cell);
		font-weight: 600;
	}

	.missing {
		color: var(--red);
	}

	.address {
		margin: 2px 0 6px;
	}

	dl {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
		gap: 10px 16px;
	}

	dd {
		font-weight: 600;
	}

	dd .muted {
		font-weight: 400;
	}

	ul {
		gap: 8px;
		max-width: 68ch;
	}

	li {
		padding-left: 14px;
		border-left: 2px solid var(--line);
	}
</style>
