<script lang="ts">
	import { resolve } from '$app/paths';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { REPOSITORY } from '#lib/source.ts';
	import Disclosure from '#lib/ui/Disclosure.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
</script>

<Page title={t().help.title} back={resolve('/app/settings')}>
	<Group title={t().help.frequent}>
		{#each t().help.questions as [question, answer], i (i)}
			<Disclosure label={question} name="help">
				<p class="muted">{answer}</p>
			</Disclosure>
		{/each}
	</Group>
	<Group>
		<Row
			icon="bug"
			label={t().help.report}
			value="GitHub"
			href="{REPOSITORY}/issues"
		/>
	</Group>
	<Note icon="shield">{t().help.scam}</Note>
</Page>
