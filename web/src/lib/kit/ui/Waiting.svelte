<script lang="ts">
	/** A transaction on its way into a block. Says so if it has failed there, or if it is gone
	 * because another one of this wallet came first. */
	import { pick } from '#lib/desktop/texts/index.ts';
	import { findTransaction } from '#lib/explorer.svelte.ts';
	import TransactionFailure from '#lib/ui/details/TransactionFailure.svelte';
	import TransactionProgress from '#lib/ui/details/TransactionProgress.svelte';
	import type { TransactionDetails } from '#lib/node/types.ts';
	import Note from '#lib/ui/Note.svelte';
	import * as common from '../texts/common.ts';
	import Result from './Result.svelte';

	interface Props {
		id: string;
		/** What is going on, such as the amount. */
		title: string;
		note?: string;
		/** Runs once, when it is in a block and has worked. */
		ondone: (tx: TransactionDetails) => void;
		/** Goes back to where it can be tried again. */
		onagain: () => void;
	}

	let { id, title, note, ondone, onagain }: Props = $props();

	const text = $derived(pick(common));
	const found = findTransaction(() => id);
	let told = false;
	$effect(() => {
		const { details } = found;
		if (told || !details || details.height === null || details.failed) return;
		told = true;
		ondone(details);
	});
</script>

{#if found.tx === null || found.tx?.failed}
	<Result kind="bad" title={text.fail.title}>
		<p class="muted">{found.tx ? text.fail.nothing : text.fail.lost}</p>
	</Result>
	{#if found.tx}<TransactionFailure details={found.details} />{/if}
	<button class="button fit" type="button" onclick={onagain}>{text.fail.again}</button>
{:else}
	<section>
		{#if note}<p class="muted">{note}</p>{/if}
		<h2 class="title">{title}</h2>
	</section>
	{#if found.tx}<section class="card stack"><TransactionProgress tx={found.tx} /></section>{/if}
	<Note icon="info">{text.wait.close}</Note>
{/if}

<style>
	h2 {
		overflow-wrap: anywhere;
	}
</style>
