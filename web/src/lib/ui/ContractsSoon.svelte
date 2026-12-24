<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { formatClock, formatDay } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import Note from './Note.svelte';

	/** Appears until contracts can be used. */
	const from = $derived(app.status?.contractsFrom);
</script>

{#if app.status && !app.status.contracts}
	<Note>
		{from
			? t().contracts.soon(formatDay(from, app.now), formatClock(from))
			: t().contracts.unavailable}
	</Note>
{/if}
