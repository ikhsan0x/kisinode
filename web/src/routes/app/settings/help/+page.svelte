<script lang="ts">
	import { resolve } from '$app/paths';
	import { t } from '#lib/i18n/index.svelte.ts';
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
</script>

<Page title={t().help.title} back={resolve('/app/settings')}>
	<Group title={t().help.frequent}>
		{#each t().help.questions as [question, answer], i (i)}
			<details name="help">
				<summary>{question}</summary>
				<p class="muted">{answer}</p>
			</details>
		{/each}
	</Group>
	<Group>
		<Row
			icon="bug"
			label={t().help.report}
			value="GitHub"
			href="https://github.com/ikhsan0x/kisinode/issues"
		/>
	</Group>
	<Note icon="shield">{t().help.scam}</Note>
</Page>

<style>
	summary {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		min-height: 48px;
		font-weight: 500;
		cursor: pointer;
	}

	summary::marker {
		content: '';
	}

	summary::after {
		content: '+';
		color: var(--muted);
		font-size: 20px;
		font-weight: 400;
	}

	[open] summary::after {
		content: '−';
	}

	p {
		padding: 0 24px 14px 0;
		font-size: 14px;
	}
</style>
