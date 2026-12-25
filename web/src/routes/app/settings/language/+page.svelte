<script lang="ts">
	import { resolve } from '$app/paths';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Radio from '#lib/ui/Radio.svelte';
</script>

<Page title={t().language.title} back={resolve('/app/settings')}>
	<Radio
		title={t().language.app}
		value={settings.stored.language}
		onchange={(language) => settings.set({ language })}
		options={[
			{ value: 'system', label: t().language.system },
			{ value: 'id', label: 'Bahasa Indonesia' },
			{ value: 'en', label: 'English' }
		]}
	/>
	<Radio
		title={t().language.numbers}
		value={settings.stored.decimal}
		onchange={(decimal) => settings.set({ decimal })}
		options={[
			{ value: ',', label: '1.250,75', note: t().language.dot },
			{ value: '.', label: '1,250.75', note: t().language.comma }
		]}
	/>
	<Note>{t().language.note}</Note>
</Page>
