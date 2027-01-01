<script lang="ts">
	import { createTokenPath } from '#lib/kit/paths.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { IconName } from '#lib/ui/icons.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import { here } from '#lib/view.ts';
	import Panel from '../Panel.svelte';
	import * as texts from '../texts/contracts.ts';
	import { pick } from '../texts/index.ts';

	/** For those who have never used a contract. */
	let { onadd }: { onadd: () => void } = $props();
	const text = $derived(pick(texts));
</script>

{#snippet start(icon: IconName, title: string, about: string)}
	<div class="start">
		<span class="icon"><Icon name={icon} size={22} width={1.8} /></span>
		<h2>{title}</h2>
		<p class="muted">{about}</p>
	</div>
{/snippet}

<Panel title={text.aboutTitle}>
	<div class="about">
		<p>{text.about}</p>
		<p>{text.aboutTry}</p>
	</div>
</Panel>
<div class="flow">
	<Panel flex="1 1 260px">
		{@render start('coin', t().contracts.newToken, text.about1)}
		<a class="button fit" href={here(createTokenPath())}>{text.token}</a>
	</Panel>
	<Panel flex="1 1 260px">
		{@render start('code', t().contracts.deploy, text.about2)}
		<a class="button quiet fit" href={here('/contracts/deploy')}>{text.deploy}</a>
	</Panel>
	<Panel flex="1 1 260px">
		{@render start('search', text.addByAddress, text.about3)}
		<button class="button quiet fit" type="button" onclick={onadd}>{text.addByAddress}</button>
	</Panel>
</div>

<style>
	.about {
		display: flex;
		flex-direction: column;
		gap: 8px;
		max-width: 760px;
		color: var(--muted);
	}

	.start {
		display: flex;
		flex-direction: column;
		gap: 6px;
		/* So that the buttons are next to each other */
		min-height: 98px;
		margin-bottom: 16px;
	}

	.icon {
		display: flex;
		color: var(--accent);
	}

	h2 {
		font-size: 16px;
		font-weight: 600;
	}
</style>
