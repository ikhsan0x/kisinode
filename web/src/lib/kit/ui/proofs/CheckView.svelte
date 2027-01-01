<script lang="ts">
	/** Checking a proof, from a link, a QR code or typed by hand. Used in the wallet and on
	 * the public page. */
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import type { Hex } from 'viem';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { whoIs, type Who } from '#lib/kit/people.ts';
	import { readLink, type Claim } from '#lib/kit/proofLink.ts';
	import { check, type Verdict } from '#lib/kit/proofs.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import * as texts from '#lib/kit/texts/proofs.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import Dialog from '#lib/ui/Dialog.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Scanner from '#lib/ui/Scanner.svelte';
	import { isDesktop } from '#lib/view.ts';
	import Result from '../Result.svelte';
	import Section from '../Section.svelte';
	import CheckForm from './CheckForm.svelte';
	import CheckResult from './CheckResult.svelte';

	interface Props {
		contract: Hex;
		/** On the public page: the server that it asks. */
		server?: string;
	}

	let { contract, server }: Props = $props();

	type Shown =
		| { state: 'form'; damaged?: boolean }
		| { state: 'checking' | 'failed'; claim: Claim }
		| { state: 'done'; claim: Claim; verdict: Verdict; who: Who; about?: Who };

	const text = $derived(pick(texts).check);
	const canScan = 'BarcodeDetector' in window;
	let shown = $state.raw<Shown>({ state: 'form' });
	let scanning = $state(false);
	let scanProblem = $state('');
	/** A new form for each proof. */
	let form = $state(0);
	/** Only the newest question counts. */
	let asked = 0;

	async function run(claim: Claim) {
		const number = ++asked;
		shown = { state: 'checking', claim };
		try {
			const verdict = await check(claim, contract);
			const who = await whoIs(claim.issuer);
			const about = claim.subject ? await whoIs(claim.subject) : undefined;
			if (number === asked) shown = { state: 'done', claim, verdict, who, about };
		} catch {
			// Nobody could be asked. That says nothing about the proof
			if (number === asked) shown = { state: 'failed', claim };
		}
	}

	function readHash() {
		if (location.hash.length < 2) return;
		const claim = readLink(location.hash);
		if (claim) return void run(claim);
		asked++;
		shown = { state: 'form', damaged: true };
	}

	onMount(readHash);

	function scanned(found: string) {
		scanning = false;
		const claim = readLink(URL.parse(found)?.hash ?? found);
		scanProblem = claim ? '' : text.scanned;
		if (claim) void run(claim);
	}

	const edit = () => {
		asked++;
		shown = { state: 'form' };
	};

	function another() {
		edit();
		form++;
		if (location.hash) void goto(location.pathname, { replaceState: true });
	}
</script>

<svelte:window onhashchange={readHash} />

{#if shown.state === 'checking'}
	<section class="card checking" role="status"><span class="spin"></span>{text.checking}</section>
{:else if shown.state === 'failed'}
	{const { claim } = $derived(shown)}
	<Result kind="unsure" title={text.cannot}>
		<p>{text.offline}</p>
		{#snippet actions()}
			<button class="button fit" type="button" onclick={() => run(claim)}>{pick(common).fail.again}</button>
		{/snippet}
	</Result>
	<button class="button quiet fit" type="button" onclick={another}>{text.another}</button>
{:else if shown.state === 'done'}
	<CheckResult claim={shown.claim} verdict={shown.verdict} who={shown.who} about={shown.about} onedit={edit} onanother={another} />
{/if}

<!-- Stays, so that the details can be changed afterwards -->
<div class="stack" hidden={shown.state !== 'form'}>
	{#if shown.state === 'form' && shown.damaged}
		<Result kind="unsure" title={text.damaged}><p>{text.damagedText}</p></Result>
	{/if}
	<Note icon="link">{text.link}</Note>
	{#if canScan}
		<button class="button quiet fit" type="button" onclick={() => (scanning = true)}>
			<Icon name="scan" />{text.scan}
		</button>
	{/if}
	{#if scanProblem}<p class="error" role="alert">{scanProblem}</p>{/if}
	{#key form}
		{#if isDesktop()}
			<Section><CheckForm oncheck={run} /></Section>
		{:else}
			<CheckForm oncheck={run} />
		{/if}
	{/key}
</div>

{#if server}
	{#if shown.state === 'form' || shown.state === 'checking'}
		<Note icon="server">{text.server} {fill(text.asked, server)}</Note>
	{:else}
		<Note icon="server">{fill(text.asked, server)}</Note>
	{/if}
{/if}

{#if scanning}
	<Dialog label={t().scan.title} onclose={() => (scanning = false)}><Scanner onscan={scanned} /></Dialog>
{/if}

<style>
	/* `.stack` would show it anyway */
	[hidden] {
		display: none;
	}

	.checking {
		display: flex;
		align-items: center;
		gap: 12px;
		font-size: 20px;
		font-weight: 700;
	}

	.spin {
		flex: none;
		width: 24px;
		height: 24px;
		border: 3px solid var(--line);
		border-top-color: var(--accent);
		border-radius: 50%;
		animation: spin 1s linear infinite;
	}

	@keyframes spin {
		to {
			rotate: 1turn;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.spin {
			animation: none;
		}
	}
</style>
