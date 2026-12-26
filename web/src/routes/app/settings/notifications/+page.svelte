<script lang="ts">
	import { t } from '#lib/i18n/index.svelte.ts';
	import { Notifications } from '#lib/notifications.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { here } from '#lib/view.ts';
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
	import Switch from '#lib/ui/Switch.svelte';

	const notifications = new Notifications();
</script>

{#snippet received()}
	<Switch
		on={settings.stored.notifyReceived}
		label={t().notifications.received}
		onchange={(on) => notifications.change('notifyReceived', on)}
	/>
{/snippet}
{#snippet included()}
	<Switch
		on={settings.stored.notifyIncluded}
		label={t().notifications.included}
		onchange={(on) => notifications.change('notifyIncluded', on)}
	/>
{/snippet}

<Page title={t().notifications.title} back={here('/settings')}>
	{#if notifications.supported}
		<Group>
			<Row
				icon="down"
				label={t().notifications.received}
				note={t().notifications.receivedNote}
				end={received}
			/>
			<Row
				icon="check"
				label={t().notifications.included}
				note={t().notifications.includedNote}
				end={included}
			/>
		</Group>
		{#if notifications.denied}<p class="error" role="alert">{t().notifications.denied}</p>{/if}
		<Note>{t().notifications.note}</Note>
	{:else}
		<p class="muted">{t().notifications.unsupported}</p>
	{/if}
</Page>
