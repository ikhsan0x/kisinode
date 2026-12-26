<script lang="ts">
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { StakedView, ValidatorView } from '#lib/node/types.ts';
	import { pick } from './texts/index.ts';
	import * as texts from './texts/staking.ts';

	interface Props {
		stake?: StakedView;
		/** Only there if it decides on blocks now. */
		work?: ValidatorView;
	}

	let { stake, work }: Props = $props();
	const text = $derived(pick(texts));
</script>

{#if work?.missing}
	<span class="tag bad">{t().validator.missing}</span>
{:else if work}
	<span class="tag good">{text.active}</span>
{:else if stake?.present}
	<span class="tag" title={t().validator.next}>{text.joins}</span>
{:else}
	<span class="tag bad" title={text.idle}>{text.inactive}</span>
{/if}
