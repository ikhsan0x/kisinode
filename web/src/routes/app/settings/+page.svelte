<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { here } from '#lib/view.ts';
	import Choice from '#lib/ui/Choice.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
	import Switch from '#lib/ui/Switch.svelte';

	const stored = $derived(settings.stored);
	const notifies = $derived(stored.notifyReceived || stored.notifyIncluded);
</script>

{#snippet map()}
	<Switch on={stored.onMap} label={t().settings.onMap} onchange={(on) => app.setOnMap(on)} />
{/snippet}
{#snippet direct()}
	<Switch on={stored.direct} label={t().settings.direct} onchange={(on) => app.setDirect(on)} />
{/snippet}

<Page title={t().settings.title} back={here('')}>
	<Group title={t().settings.wallet}>
		<Row icon="key" label={t().settings.words} href={here('/settings/phrase')} />
		<Row icon="lock" label={t().settings.security} href={here('/settings/security')} />
		{#if app.status?.sessions}
			<Row icon="clock" label={t().sessions.title} href={here('/settings/sessions')} />
		{/if}
		<Row
			icon="globe"
			label={t().connect.sites}
			value={String(stored.sites.length)}
			href={here('/settings/sites')}
		/>
		{#if app.status?.services}
			<Row icon="file" label={t().names.title} href={here('/names')} />
		{/if}
		<Row
			icon="people"
			label={t().settings.contacts}
			value={String(stored.contacts.length)}
			href={here('/settings/contacts')}
		/>
	</Group>
	<Group title={t().settings.look}>
		<div class="theme">
			<span><span class="muted"><Icon name="moon" /></span>{t().settings.theme}</span>
			<Choice
				label={t().settings.theme}
				value={stored.theme === 'dark' ? stored.night : stored.theme}
				onchange={(look) => settings.setLook(look)}
				options={[
					{ value: 'black', label: t().settings.dark },
					{ value: 'dim', label: t().settings.dim },
					{ value: 'light', label: t().settings.light },
					{ value: 'system', label: t().settings.system }
				]}
			/>
		</div>
		<Row
			icon="globe"
			label={t().settings.language}
			value={t().settings.languageName}
			href={here('/settings/language')}
		/>
		<Row
			icon="bell"
			label={t().settings.notifications}
			value={notifies ? t().settings.on : t().settings.off}
			href={here('/settings/notifications')}
		/>
	</Group>
	<Group title={t().settings.node}>
		<Row icon="pin" label={t().settings.onMap} note={t().settings.onMapNote} end={map} />
		<Row icon="globe" label={t().settings.direct} note={t().settings.directNote} end={direct} />
	</Group>
	<Group title={t().settings.app}>
		<Row icon="help" label={t().settings.help} href={here('/settings/help')} />
		<Row icon="info" label={t().settings.about} href={here('/settings/about')} />
	</Group>
</Page>

<style>
	.theme {
		display: flex;
		flex-direction: column;
		gap: 8px;
		padding: 10px 0;
	}

	.theme > span {
		display: flex;
		align-items: center;
		gap: 12px;
		font-weight: 500;
	}

	.muted {
		display: flex;
	}
</style>
