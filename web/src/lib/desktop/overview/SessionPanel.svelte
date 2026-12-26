<script lang="ts">
	/** The session that signs payments on this device. */
	import { app } from '#lib/app.svelte.ts';
	import { formatAmount, formatDuration, formatInteger } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { KEYS, openSessions } from '#lib/sessions.svelte.ts';
	import Fact from '#lib/ui/Fact.svelte';
	import Meter from '#lib/ui/Meter.svelte';
	import { here } from '#lib/view.ts';
	import Facts from '../Facts.svelte';
	import Panel from '../Panel.svelte';
	import { pick } from '../texts/index.ts';
	import * as texts from '../texts/overview.ts';

	let { flex }: { flex?: string } = $props();

	const text = $derived(pick(texts));
	const sessions = openSessions();
	/** The one of the user comes first, and those of websites only if there is no other. */
	const current = $derived.by(() => {
		const usable = (sessions.list ?? []).filter(
			({ here, expires, nextKey }) => here && expires > app.now && nextKey < KEYS
		);
		return usable.find(({ name }) => !name) ?? usable.at(0);
	});
</script>

{#snippet aside()}
	{#if current}<a class="link" href={here('/settings/sessions')}>{text.change}</a>{/if}
{/snippet}

<Panel title={text.session} {aside} {flex}>
	{#if current}
		{const left = $derived(KEYS - current.nextKey)}
		{#if current.name}<p class="name">{current.name}</p>{/if}
		<p class="small muted note">{text.invite}</p>
		<Meter share={left / KEYS} />
		<Facts>
			<Fact label={text.paymentsLeft}>
				{t().sessions.usedOf(formatInteger(left), formatInteger(KEYS))}
			</Fact>
			<Fact label={t().sessions.left}>{formatAmount(current.limit)} KISI</Fact>
			<Fact label={text.ends}>{text.endsIn(formatDuration(current.expires - app.now))}</Fact>
		</Facts>
		<a class="button quiet fit" href={here('/settings/sessions')}>{t().sessions.end}</a>
	{:else if sessions.list}
		<p class="small muted note">{text.invite}</p>
		<a class="button quiet fit" href={here('/settings/sessions')}>{t().sessions.start}</a>
	{/if}
</Panel>

<style>
	.name {
		overflow-wrap: anywhere;
		font-weight: 600;
	}

	.note {
		margin-bottom: 12px;
	}

	a.button {
		display: flex !important;
		margin-top: 10px;
	}
</style>
