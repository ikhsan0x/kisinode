<script lang="ts">
	import { resolve } from '$app/paths';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
	import Switch from '#lib/ui/Switch.svelte';

	const supported = 'Notification' in window;
	let denied = $state(supported && Notification.permission === 'denied');

	async function change(key: 'notifyReceived' | 'notifyIncluded', on: boolean) {
		if (on && Notification.permission !== 'granted') {
			denied = (await Notification.requestPermission()) !== 'granted';
			if (denied) return;
		}
		settings.set({ [key]: on });
	}
</script>

{#snippet received()}
	<Switch
		on={settings.stored.notifyReceived}
		label={t().notifications.received}
		onchange={(on) => change('notifyReceived', on)}
	/>
{/snippet}
{#snippet included()}
	<Switch
		on={settings.stored.notifyIncluded}
		label={t().notifications.included}
		onchange={(on) => change('notifyIncluded', on)}
	/>
{/snippet}

<Page title={t().notifications.title} back={resolve('/app/settings')}>
	{#if supported}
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
		{#if denied}<p class="error" role="alert">{t().notifications.denied}</p>{/if}
		<Note>{t().notifications.note}</Note>
	{:else}
		<p class="muted">{t().notifications.unsupported}</p>
	{/if}
</Page>
