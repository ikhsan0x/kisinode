<script lang="ts">
	import { resolve } from '$app/paths';
	import { app } from '#lib/app.svelte.ts';
	import logo from '#lib/assets/logo.svg';
	import { shortId } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { LICENSE, SOURCE } from '#lib/source.ts';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Row from '#lib/ui/Row.svelte';
</script>

<Page title={t().about.title} back={resolve('/app/settings')}>
	<section>
		<img src={logo} alt="" width="84" height="84" />
		<p class="name">Kisinode</p>
		<p class="muted" lang="en">Post-quantum blockchain in your hand</p>
	</section>
	<Group>
		<Row icon="link" label={t().about.source} value="GitHub" href={SOURCE} />
		<Row
			icon="file"
			label={t().about.license}
			value={t().about.licenseValue}
			href={LICENSE}
		/>
	</Group>
	{#if app.status}
		<Group title={t().about.technical}>
			<Fact label={t().about.network}>{t().about.networkValue(app.status.chainId)}</Fact>
			<Fact label="Genesis">
				<CopyButton text={app.status.network} label={shortId(app.status.network)} />
			</Fact>
			<Fact label={t().about.signature}>ML-DSA-44</Fact>
		</Group>
	{/if}
	<Note>{t().about.warning}</Note>
</Page>

<style>
	section {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 4px;
		padding: 12px 0;
		text-align: center;
	}

	.name {
		margin-top: 8px;
		font-size: 24px;
		font-weight: 700;
	}
</style>
