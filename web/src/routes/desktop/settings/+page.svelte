<script lang="ts">
	import { docsPath } from '#lib/docs/paths.ts';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import { shortId } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { Notifications } from '#lib/notifications.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { LICENSE, REPOSITORY, SOURCE } from '#lib/source.ts';
	import { other } from '#lib/view.ts';
	import Facts from '#lib/desktop/Facts.svelte';
	import Line from '#lib/desktop/Line.svelte';
	import Panel from '#lib/desktop/Panel.svelte';
	import ThemePicker from '#lib/desktop/settings/ThemePicker.svelte';
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as texts from '#lib/desktop/texts/settings.ts';
	import Choice from '#lib/ui/Choice.svelte';
	import CopyButton from '#lib/ui/CopyButton.svelte';
	import Disclosure from '#lib/ui/Disclosure.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Page from '#lib/ui/Page.svelte';
	import Switch from '#lib/ui/Switch.svelte';

	const text = $derived(pick(texts));
	const { stored } = $derived(settings);
	const notifications = new Notifications();

	/** The build knows its commit, unless it was made from a download. */
	const commit = __COMMIT__;

	async function openWebsite(view: 'mobile' | 'desktop') {
		settings.set({ view });
		if (view === 'mobile') await goto(other(page.url));
	}
</script>

<Page title={t().settings.title} wide>
	<div class="flow">
		<div class="stacked main">
			<Panel title={text.look}><ThemePicker /></Panel>
			<Panel title={text.language}>
				<div class="pairs">
					<div>
						<span class="label">{t().language.app}</span>
						<Choice
							label={t().language.app}
							value={stored.language}
							onchange={(language) => settings.set({ language })}
							options={[
								{ value: 'en', label: 'English' },
								{ value: 'id', label: 'Indonesia' },
								{ value: 'system', label: t().settings.system }
							]}
						/>
					</div>
					<div>
						<span class="label">{t().language.numbers}</span>
						<Choice
							label={t().language.numbers}
							value={stored.decimal}
							onchange={(decimal) => settings.set({ decimal })}
							options={[
								{ value: '.', label: '1,250.75' },
								{ value: ',', label: '1.250,75' }
							]}
						/>
					</div>
				</div>
				<p class="muted small note">{t().language.note}</p>
			</Panel>
			<Panel title={text.help}>
				{#snippet aside()}
					<a class="link" href="{REPOSITORY}/issues" target="_blank" rel="noreferrer">{text.report}</a>
				{/snippet}
				<div class="questions">
					{#each t().help.questions as [question, answer], i (i)}
						<Disclosure label={question} name="help"><p class="muted">{answer}</p></Disclosure>
					{/each}
				</div>
				<Note icon="shield">{t().help.scam}</Note>
			</Panel>
		</div>
		<div class="stacked side">
			<Panel title={t().notifications.title}>
				{#if notifications.supported}
					<Line icon="down" title={t().notifications.received} note={t().notifications.receivedNote}>
						<Switch
							on={stored.notifyReceived}
							label={t().notifications.received}
							onchange={(on) => notifications.change('notifyReceived', on)}
						/>
					</Line>
					<Line icon="check" title={t().notifications.included} note={t().notifications.includedNote}>
						<Switch
							on={stored.notifyIncluded}
							label={t().notifications.included}
							onchange={(on) => notifications.change('notifyIncluded', on)}
						/>
					</Line>
					{#if notifications.denied}
						<p class="error" role="alert">{t().notifications.denied}</p>
					{/if}
					<p class="muted small note">{t().notifications.note}</p>
				{:else}
					<p class="muted">{t().notifications.unsupported}</p>
				{/if}
			</Panel>
			<Panel title={text.device}>
				<Line icon="pin" title={text.map} note={t().settings.onMapNote}>
					<Switch on={stored.onMap} label={text.map} onchange={(on) => app.setOnMap(on)} />
				</Line>
				<Line icon="globe" title={t().settings.direct} note={t().settings.directNote}>
					<Switch on={stored.direct} label={t().settings.direct} onchange={(on) => app.setDirect(on)} />
				</Line>
				<div class="website">
					<span class="label">{text.website}</span>
					<Choice
						label={text.website}
						value={stored.view ?? 'desktop'}
						onchange={openWebsite}
						options={[
							{ value: 'desktop', label: text.desktop },
							{ value: 'mobile', label: text.mobile }
						]}
					/>
					<p class="muted small note">{text.websiteNote}</p>
				</div>
			</Panel>
			<Panel title={text.about}>
				<Facts>
					<Fact label={text.version}><span class="mono">{commit.slice(0, 8)}</span></Fact>
					<Fact label={t().help.docs}>
						<a href={docsPath(settings.language)} target="_blank" rel="noreferrer">{t().help.docsNote}</a>
					</Fact>
					<Fact label={t().about.source}>
						<a href={SOURCE} target="_blank" rel="noreferrer">GitHub</a>
					</Fact>
					<Fact label={t().about.license}>
						<a href={LICENSE} target="_blank" rel="noreferrer">{t().about.licenseValue}</a>
					</Fact>
					{#if app.status}
						<Fact label={t().about.network}>{t().about.networkValue(app.status.chainId)}</Fact>
						<Fact label="Genesis">
							<CopyButton text={app.status.network} label={shortId(app.status.network)} />
						</Fact>
					{/if}
					<Fact label={t().about.signature}>ML-DSA-44</Fact>
				</Facts>
				<p class="muted small note">{t().about.warning}</p>
			</Panel>
		</div>
	</div>
</Page>

<style>
	.main {
		flex: 3 1 480px;
	}

	.side {
		flex: 2 1 300px;
	}

	.pairs {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
		gap: 16px;
	}

	.note {
		margin-top: 10px;
	}

	.questions {
		margin: -8px 0 12px;
	}

	.questions > :global(* + *) {
		border-top: 1px solid var(--line);
	}

	.website {
		padding-top: 12px;
		border-top: 1px solid var(--line);
	}
</style>
