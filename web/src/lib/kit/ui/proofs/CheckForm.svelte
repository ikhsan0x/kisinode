<script lang="ts">
	/** Everything about a proof, typed by hand: for those who have no link. */
	import { pick } from '#lib/desktop/texts/index.ts';
	import { readPerson } from '#lib/kit/people.ts';
	import { readSecret, type Claim } from '#lib/kit/proofLink.ts';
	import * as texts from '#lib/kit/texts/proofs.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import Choice from '#lib/ui/Choice.svelte';
	import FileDrop, { type Fingerprinted } from './FileDrop.svelte';

	interface Props {
		oncheck: (claim: Claim) => void;
	}

	let { oncheck }: Props = $props();

	const text = $derived(pick(texts).check);
	const uid = $props.id();
	let kind = $state<'file' | 'text'>('file');
	let file = $state.raw<Fingerprinted>();
	let said = $state('');
	let issuer = $state('');
	let topic = $state('');
	let subject = $state('');
	let secret = $state('');
	let problem = $state<{ field: 'issuer' | 'subject' | 'secret' | 'rest'; message: string }>();
	let busy = $state(false);

	const clean = (value: string) => value.trim().normalize('NFC');

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		problem = undefined;
		const code = readSecret(secret);
		if (!clean(topic) || (kind === 'text' && !clean(said))) problem = { field: 'rest', message: text.errFields };
		else if (!code) problem = { field: 'secret', message: text.errSecret };
		if (problem || !code) return;
		busy = true;
		try {
			const from = await readPerson(issuer).catch(() => {
				problem = { field: 'issuer', message: text.errIssuer };
			});
			const about = subject.trim()
				? await readPerson(subject).catch(() => {
						problem ??= { field: 'subject', message: text.errSubject };
					})
				: undefined;
			if (problem || !from) return;
			const content = kind === 'text' ? { text: clean(said) } : { print: file!.print, file: file!.name };
			oncheck({
				issuer: from.hex.toLowerCase() as Claim['issuer'],
				topic: clean(topic),
				subject: about?.hex.toLowerCase() as Claim['subject'],
				secret: code,
				...content
			});
		} finally {
			busy = false;
		}
	}
</script>

{#snippet error(field: string)}
	{#if problem?.field === field}<p class="small error" role="alert">{problem.message}</p>{/if}
{/snippet}

<form class="stack" onsubmit={submit} oninput={() => (problem = undefined)}>
	<Choice
		label={text.now}
		options={[
			{ value: 'file', label: text.file },
			{ value: 'text', label: text.type }
		]}
		value={kind}
		onchange={(value) => (kind = value)}
	/>
	<!-- Both stay, so that switching does not lose the file -->
	<div hidden={kind !== 'file'}><FileDrop bind:chosen={file} /></div>
	{#if kind === 'text'}
		<div>
			<label class="label" for="{uid}-text">{text.text}</label>
			<textarea id="{uid}-text" class="field" rows="2" dir="auto" bind:value={said}></textarea>
		</div>
	{/if}
	<div>
		<label class="label" for="{uid}-issuer">{text.issuer}</label>
		<input
			id="{uid}-issuer"
			class="field"
			autocomplete="off"
			autocapitalize="off"
			spellcheck="false"
			placeholder="sekolah.kisi"
			aria-invalid={problem?.field === 'issuer'}
			aria-describedby="{uid}-hint"
			bind:value={issuer}
		/>
		{@render error('issuer')}
		<p id="{uid}-hint" class="small muted hint">{text.issuerHint}</p>
	</div>
	<div>
		<label class="label" for="{uid}-topic">{text.topic}</label>
		<input id="{uid}-topic" class="field" autocomplete="off" dir="auto" bind:value={topic} />
		<p class="small muted hint">{text.topicHint}</p>
	</div>
	<div>
		<label class="label" for="{uid}-subject">{fill(text.optional, text.subject)}</label>
		<input
			id="{uid}-subject"
			class="field"
			autocomplete="off"
			autocapitalize="off"
			spellcheck="false"
			placeholder={t().send.addressPlaceholder}
			aria-invalid={problem?.field === 'subject'}
			bind:value={subject}
		/>
		{@render error('subject')}
	</div>
	<div>
		<label class="label" for="{uid}-secret">{text.secret}</label>
		<input
			id="{uid}-secret"
			class="field mono"
			autocomplete="off"
			autocapitalize="off"
			spellcheck="false"
			aria-invalid={problem?.field === 'secret'}
			bind:value={secret}
		/>
		{@render error('secret')}
		<p class="small muted hint">{text.secretHint}</p>
	</div>
	{@render error('rest')}
	<button class="button fit" disabled={busy || (kind === 'file' && !file) || !issuer.trim()}>{text.now}</button>
</form>

<style>
	textarea {
		display: block;
		padding-block: 11px;
		resize: vertical;
	}

	.hint {
		margin-top: 6px;
	}
</style>
