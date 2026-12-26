<script lang="ts">
	/** Starts the node, and shows pages only once they have what they need. Around every
	 * page of both websites. */
	import type { Snippet } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { app } from '#lib/app.svelte.ts';
	import logo from '#lib/assets/logo.svg';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { isRunning, keepAwake } from '#lib/validator.ts';
	import { here } from '#lib/view.ts';

	let { children }: { children: Snippet } = $props();

	const atOnboarding = $derived(
		[here('/welcome'), here('/restore')].some((path) => page.url.pathname.startsWith(path))
	);
	/** Whether the current page fits to what there is. If not, the effect moves on. */
	const fits = $derived(
		app.phase === 'ready' ? !atOnboarding : app.phase === 'welcome' && atOnboarding
	);

	app.start();

	$effect(() => {
		settings.applyTheme();
		const media = matchMedia('(prefers-color-scheme: light)');
		const update = () => settings.applyTheme();
		media.addEventListener('change', update);
		return () => media.removeEventListener('change', update);
	});

	const validates = $derived(isRunning(app.status?.validator));
	$effect(() => (validates ? keepAwake() : undefined));

	$effect(() => {
		if (app.phase === 'welcome' && !atOnboarding) void goto(here('/welcome'), { replaceState: true });
		if (app.phase === 'ready' && atOnboarding) void goto(here(''), { replaceState: true });
	});
</script>

{#snippet message(title: string, text: string)}
	<img src={logo} alt="" width="72" height="72" />
	<h1 class="title">{title}</h1>
	<p class="muted">{text}</p>
{/snippet}

<!-- The browser asks before it closes the page of a validator -->
<svelte:window onbeforeunload={(event) => validates && event.preventDefault()} />

{#if fits}
	{@render children()}
{:else}
	<div class="message" role="status">
		{#if app.phase === 'no-network'}
			{@render message(t().start.noNetworkTitle, t().start.noNetwork)}
			<a class="button" href={resolve('/bench')}>{t().start.measure}</a>
		{:else if app.phase === 'other-tab'}
			{@render message(t().start.otherTabTitle, t().start.otherTab)}
			<button class="button" type="button" onclick={() => app.takeOver()}>{t().start.useHere}</button>
		{:else if app.phase === 'crashed'}
			{@render message(t().start.crashedTitle, t().start.crashed)}
			<button class="button" type="button" onclick={() => location.reload()}>
				{t().start.reload}
			</button>
		{:else}
			<img src={logo} alt="" width="72" height="72" />
			<p class="muted">{t().common.loading}</p>
		{/if}
	</div>
{/if}

<style>
	.message {
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 14px;
		max-width: 400px;
		min-height: 100dvh;
		margin: 0 auto;
		padding: 24px;
		text-align: center;
	}
</style>
