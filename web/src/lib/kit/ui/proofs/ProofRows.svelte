<script lang="ts" module>
	import type { Verdict } from '#lib/kit/proofs.ts';

	export interface ProofRow {
		/** Of `idOf`. */
		id: string;
		content: string;
		title: string;
		/** Who has issued it, or for whom. */
		who: string;
		state: Verdict['state'];
		/** Missing if the chain does not have it. */
		issued?: number;
	}
</script>

<script lang="ts">
	/** Proofs, one per line. On computers, a table. */
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as texts from '#lib/kit/texts/proofs.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import { here, isDesktop } from '#lib/view.ts';
	import Section from '../Section.svelte';
	import StateTag from './StateTag.svelte';
	import { dayOf } from './dates.ts';

	interface Props {
		title: string;
		/** Heading of the column with names. */
		whoTitle: string;
		rows: ProofRow[];
		/** Without a box of its own, inside of another one. */
		plain?: boolean;
	}

	let { title, whoTitle, rows, plain = false }: Props = $props();

	const text = $derived(pick(texts));
	const link = (id: string) => `${here('/proofs/one')}?p=${id}`;
</script>

{#snippet lines()}
	{#each rows as row (row.id)}
		<a class="line" href={link(row.id)} data-proof={row.content}>
			<span class="what">
				<bdi>{row.title}</bdi>
				<span class="small muted">
					<bdi>{row.who}</bdi>{row.who && row.issued ? ' · ' : ''}{row.issued ? dayOf(row.issued) : ''}
				</span>
			</span>
			<StateTag state={row.state} />
			<Icon name="next" size={18} />
		</a>
	{/each}
{/snippet}

{#if plain}
	{@render lines()}
{:else if isDesktop()}
	<Section {title}>
		<div class="scroller">
			<table class="table">
				<thead>
					<tr>
						<th>{text.check.topic}</th>
						<th>{whoTitle}</th>
						<th>{text.check.confirmed}</th>
						<th>{text.list.state}</th>
					</tr>
				</thead>
				<tbody>
					{#each rows as row (row.id)}
						<tr data-proof={row.content}>
							<th><a href={link(row.id)}><bdi>{row.title}</bdi></a></th>
							<td><bdi>{row.who}</bdi></td>
							<td>{row.issued ? dayOf(row.issued) : ''}</td>
							<td><StateTag state={row.state} /></td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	</Section>
{:else}
	<Section rows>{@render lines()}</Section>
{/if}

<style>
	td,
	th {
		overflow-wrap: anywhere;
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

	.what {
		display: flex;
		flex: 1;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
		font-weight: 500;
	}

	.what .small {
		font-weight: 400;
	}
</style>
