<script lang="ts">
	import { docsPath } from '#lib/docs/paths.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { REPOSITORY } from '#lib/source.ts';
	import { here } from '#lib/view.ts';
	import Disclosure from '#lib/ui/Disclosure.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
</script>

<Page title={t().help.title} back={here('/settings')}>
	<Group title={t().help.frequent}>
		{#each t().help.questions as [question, answer], i (i)}
			<Disclosure label={question} name="help">
				<p class="muted">{answer}</p>
			</Disclosure>
		{/each}
	</Group>
	<Group>
		<Row
			icon="file"
			label={t().help.docs}
			note={t().help.docsNote}
			href={docsPath(settings.language)}
			newTab
		/>
		<Row
			icon="bug"
			label={t().help.report}
			value="GitHub"
			href="{REPOSITORY}/issues"
		/>
	</Group>
	<Note icon="shield">{t().help.scam}</Note>
</Page>
