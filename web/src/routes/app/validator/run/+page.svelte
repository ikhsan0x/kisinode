<script lang="ts">
	import { t } from '#lib/i18n/index.svelte.ts';
	import { here } from '#lib/view.ts';
	import Group from '#lib/ui/Group.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
	import RunValidator from '#lib/ui/RunValidator.svelte';
</script>

<Page title={t().runValidator.title} back={here('/validator')} tab="explore">
	<RunValidator />
	<Group>
		<Row label={t().runValidator.server} note={t().runValidator.serverNote} href={t().runValidator.serverPath} />
	</Group>
	<section class="card stack">
		<h2>{t().validator.howTitle}</h2>
		<ul class="stack">
			{#each t().runValidator.how as line (line)}<li>{line}</li>{/each}
		</ul>
	</section>
</Page>

<style>
	h2 {
		font-size: 16px;
		font-weight: 600;
	}

	ul {
		gap: 8px;
	}

	li {
		padding-left: 14px;
		border-left: 2px solid var(--line);
	}
</style>
