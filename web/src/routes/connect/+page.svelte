<script lang="ts">
	import { onMount } from 'svelte';
	import { resolve } from '$app/paths';
	import { explainCall, signatureOf, type Call as Explained } from '#lib/abi.ts';
	import { app } from '#lib/app.svelte.ts';
	import logo from '#lib/assets/logo.svg';
	import { formatAmount, formatCost, fromUnits, nameOf, toUnits, visible } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import type { Call, Key, Prepared } from '#lib/node/types.ts';
	import {
		REJECTED,
		RequestError,
		carryOut,
		connect,
		highestFee,
		isTrustworthy,
		prepare,
		read,
		wishOf,
		type Asked
	} from '#lib/requests.ts';
	import { RpcError } from '#lib/rpc.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import AddressText from '#lib/ui/AddressText.svelte';
	import Fact from '#lib/ui/Fact.svelte';
	import Group from '#lib/ui/Group.svelte';
	import HideSwitch from '#lib/ui/HideSwitch.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Note from '#lib/ui/Note.svelte';
	import SessionFacts from '#lib/ui/SessionFacts.svelte';
	import Unlock from '#lib/ui/Unlock.svelte';

	/** The page that has opened this window. */
	let opener: Window | null = null;
	let stage = $state<'loading' | 'alone' | 'no-wallet' | 'waiting' | 'asked' | 'done'>('loading');
	/** Who asks. The browser vouches for this, whatever the website says. */
	let origin = $state('');
	let id: unknown;
	/** Whether people had time to see what this is. A website could open the window right
	 * under a double click. */
	let seen = $state(false);
	let asked = $state.raw<Asked>();
	/** What each call of it does, as soon as all are known. `null` for one that nobody knows. */
	let explained = $state.raw<(Explained | null)[]>();
	/** Who has opened the session that is to be closed. */
	let opened = $state<string>();
	let prepared = $state.raw<Prepared>();
	/** Whether only validators may see it before it is in a block. The website proposes. */
	let hidden = $state(false);
	/** Why the network would refuse it. */
	let refusal = $state('');

	const text = $derived(t().connect);
	const host = $derived(origin && new URL(origin).host);
	const total = $derived.by(() => {
		if (asked?.kind !== 'send') return '0';
		return fromUnits(asked.calls.reduce((sum, { value }) => sum + toUnits(value ?? '0'), 0n));
	});

	onMount(() => {
		settings.applyTheme();
		opener = window.opener;
		if (!opener) {
			stage = 'alone';
			return;
		}
		addEventListener('message', hear);
		app.openWallet().then(
			(hasWallet) => {
				stage = hasWallet ? 'waiting' : 'no-wallet';
				// Nobody knows yet who has opened this window. So it does not tell whether there
				// is a wallet
				opener?.postMessage({ kisinode: 1, type: 'ready' }, '*');
			},
			(error) => {
				console.error(error);
				refusal = t().errors.unexpected;
			}
		);
		const events = ['focus', 'blur', 'visibilitychange'];
		events.forEach((name) => addEventListener(name, look));
		look();
		return () => {
			removeEventListener('message', hear);
			events.forEach((name) => removeEventListener(name, look));
			clearTimeout(timer);
		};
	});

	let timer: ReturnType<typeof setTimeout> | undefined;

	/** Starts again whenever the window comes to the front. */
	function look() {
		seen = false;
		clearTimeout(timer);
		if (document.visibilityState !== 'visible' || !document.hasFocus()) return;
		timer = setTimeout(() => (seen = true), 600);
	}

	async function hear({ source, origin: from, data }: MessageEvent) {
		if (source !== opener || data?.kisinode !== 1 || data.type !== 'request' || stage !== 'waiting') return;
		if (!isTrustworthy(from)) {
			refusal = text.untrusted;
			return;
		}
		stage = 'asked';
		look();
		origin = from;
		id = data.id;
		try {
			asked = await read(origin, data.method, data.params);
		} catch (error) {
			return fail(error);
		}
		if (asked.kind === 'send') {
			hidden = asked.hidden;
			void explain(asked.calls);
		}
		if (asked.kind === 'close') opened = await app.call('sessionName', asked.number);
		const wish = wishOf(asked);
		if (!wish) return;
		try {
			prepared = await prepare(wish);
		} catch (error) {
			// The website may have made a mistake, or the balance is too low
			refusal = error instanceof RpcError ? error.message : t().errors.unexpected;
		}
	}

	async function explain(calls: Call[]) {
		const all = calls.map(({ to, input }) =>
			input && input !== '0x' ? explainCall(to!, input.replace(/^0x/, '')).catch(() => null) : null
		);
		explained = await Promise.all(all);
	}

	function answer(reply: { result: unknown } | { error: { code: number; message: string } }): void {
		opener?.postMessage({ kisinode: 1, type: 'answer', id, ...reply }, origin);
		stage = 'done';
		window.close();
	}

	function fail(error: unknown): void {
		const code = error instanceof RequestError ? error.code : -32603;
		answer({ error: { code, message: error instanceof Error ? error.message : 'internal error' } });
	}

	const reject = () => answer({ error: { code: REJECTED, message: 'the user has said no' } });

	async function allow(): Promise<void> {
		connect(origin);
		const { hex } = await app.call('readAddress', app.address);
		answer({ result: { account: hex.toLowerCase() } });
	}

	async function unlock(key: Key): Promise<void> {
		if (!asked) return;
		try {
			const wanted = asked.kind === 'send' ? { ...asked, hidden } : asked;
			answer({ result: await carryOut(wanted, origin, key, prepared) });
		} catch (error) {
			if (error instanceof RequestError) return fail(error);
			// A wrong password, or something that the user can read
			if (error instanceof RpcError) refusal = error.message;
			else throw error;
		}
	}

	/** What a domain has besides the fields that have a line of their own. */
	const otherFields = (domain: Record<string, unknown>) =>
		Object.entries(domain).filter(([name]) => !['name', 'version', 'chainId', 'verifyingContract'].includes(name));

	const functionOf = ({ item }: Explained) => signatureOf(item);
	const titles = $derived({
		connect: text.connectTitle,
		send: text.sendTitle,
		message: text.messageTitle,
		typed: text.messageTitle,
		open: text.sessionTitle,
		close: text.closeTitle
	});
</script>

<svelte:head>
	<title>{text.title} · Kisinode</title>
	<meta name="robots" content="noindex" />
</svelte:head>

{#snippet step(call: Call, known: Explained | null | undefined)}
	<div class="card stack">
		{#if call.input && call.input !== '0x'}
			<p class="mono wrap">
				<b>{known ? functionOf(known) : text.unknown(call.input.slice(0, 10))}</b>
			</p>
			{#if known}
				{#each known.args as { name, text }, i (i)}
					<p class="small wrap"><span class="muted">{name}</span> {visible(text)}</p>
				{/each}
				{#if known.namedBy === 'guessed'}<p class="small muted">{t().call.guessed}</p>{/if}
			{:else if known === undefined}
				<p class="small muted">{t().common.loading}</p>
			{:else}
				<p class="small muted">{text.allBytes(call.input.length / 2 - 1)}</p>
				<pre class="small muted">{call.input}</pre>
			{/if}
			{#if call.value !== '0'}<p class="numeric"><b>{formatAmount(call.value!, 18)} KISI</b></p>{/if}
			<p class="small muted">{t().contracts.contract}: {nameOf(call.to!)}</p>
		{:else}
			<p><b>{text.pays(formatAmount(call.value!, 18))}</b></p>
		{/if}
		<AddressText address={call.to!} />
	</div>
{/snippet}

<main>
	<header>
		<img src={logo} alt="" width="28" height="28" />
		<b>Kisinode</b>
		{#if app.address}<span class="mono muted">{nameOf(app.address)}</span>{/if}
	</header>

	{#if stage === 'alone'}
		<h1 class="title">{text.aloneTitle}</h1>
		<p class="muted">{text.alone}</p>
		<a class="button" href={resolve('/app')}>{t().lost.app}</a>
	{:else if stage === 'no-wallet'}
		<h1 class="title">{text.noWalletTitle}</h1>
		<p class="muted">{text.noWallet}</p>
		<a class="button" href={resolve('/app')} target="_blank">{t().start.create}</a>
		<button class="button quiet" type="button" onclick={() => location.reload()}>{text.again}</button>
	{:else if stage === 'asked' && asked}
		<section class="site">
			<Icon name="globe" size={22} />
			<span><b>{host}</b><span class="small muted">{titles[asked.kind]}</span></span>
		</section>

		{#if asked.kind === 'connect'}
			<Group>
				<p class="line"><Icon name="check" size={18} />{text.mayKnow}</p>
				<p class="line"><Icon name="check" size={18} />{text.mayAsk}</p>
				<p class="line muted"><Icon name="lock" size={18} />{text.mayNot}</p>
			</Group>
			<div class="card"><AddressText address={app.address} /></div>
			<button class="button" type="button" disabled={!seen} onclick={allow}>{text.allow}</button>
		{:else}
			{#if asked.kind === 'send'}
				{#if asked.calls.length > 1}<p class="muted">{text.steps(asked.calls.length)}</p>{/if}
				{#each asked.calls as call, i (i)}{@render step(call, explained?.[i])}{/each}
			{:else if asked.kind === 'message'}
				<pre class="card">{asked.text}</pre>
				<p class="small muted">{text.messageNote}</p>
			{:else if asked.kind === 'typed'}
				<Group>
					<Fact label={text.type}>{visible(asked.type)}</Fact>
					<Fact label={text.app}>{visible(String(asked.domain.name || '–'))}</Fact>
					<Fact label={text.version}>{visible(String(asked.domain.version ?? '–'))}</Fact>
					<Fact label={text.chain}>{asked.domain.chainId ?? '–'}</Fact>
					<Fact label={t().contracts.contract}>
						{#if asked.contract}<AddressText address={asked.contract} />{:else}–{/if}
					</Fact>
					{#each otherFields(asked.domain) as [label, value] (label)}
						<Fact label={visible(label)}>{visible(JSON.stringify(value))}</Fact>
					{/each}
				</Group>
				<pre class="card">{asked.fields}</pre>
				<Note>{text.typedNote}</Note>
			{:else if asked.kind === 'open'}
				<Group><SessionFacts permissions={asked.permissions} /></Group>
				<Note>{text.sessionNote}</Note>
			{:else if asked.kind === 'close'}
				<Group><Fact label={text.session}>{asked.number}</Fact></Group>
				{#if opened && opened !== host}<p class="error">{text.otherSite(opened)}</p>{/if}
			{/if}

			{#if prepared}
				<Group>
					{#if total !== '0'}<Fact label={t().transaction.value}>{formatAmount(total, 18)} KISI</Fact>{/if}
					<Fact label={text.fee}>{formatCost(highestFee(prepared))} KISI</Fact>
				</Group>
			{:else if wishOf(asked) && !refusal}
				<p class="muted">{t().contracts.trying}</p>
			{/if}
			{#if refusal}
				<p class="error" role="alert">{text.refused} <span class="wrap">{refusal}</span></p>
			{:else if (prepared || !wishOf(asked)) && (explained || asked.kind !== 'send')}
				{#if asked.kind === 'send'}<HideSwitch bind:on={hidden} />{/if}
				<Unlock submit={text.confirm} working={t().send.working} onunlock={unlock} />
			{/if}
		{/if}
		<button class="button quiet" type="button" onclick={reject}>{text.reject}</button>
	{:else if stage === 'done'}
		<p class="muted">{text.done}</p>
	{:else}
		<p class={refusal ? 'error' : 'muted'} role="status">{refusal || t().common.loading}</p>
	{/if}
</main>

<style>
	main {
		display: flex;
		flex-direction: column;
		gap: 16px;
		max-width: 480px;
		min-height: 100dvh;
		margin: 0 auto;
		padding: 16px 16px calc(20px + env(safe-area-inset-bottom));
	}

	header {
		display: flex;
		align-items: center;
		gap: 10px;
	}

	header .mono {
		margin-left: auto;
	}

	b {
		font-weight: 600;
	}

	.site {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 14px;
		border: 1px solid var(--edge);
		border-radius: 12px;
	}

	.site b {
		display: block;
		overflow-wrap: anywhere;
		font-size: 18px;
	}

	.line {
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 46px;
		padding: 8px 0;
	}

	pre {
		overflow: auto;
		max-height: 40dvh;
		margin: 0;
		font-family: var(--mono);
		font-size: 14px;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}

	.wrap {
		overflow-wrap: anywhere;
	}
</style>
