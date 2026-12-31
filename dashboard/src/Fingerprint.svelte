<script lang="ts">
	import { node } from './api.svelte';
	import Icon from './Icon.svelte';
	import { supported } from './passkey';
	import { settings, t } from './texts.svelte';
	import type { State } from './types';

	let { state: now }: { state: State } = $props();

	let code = $state('');
	/** What the code is typed for: a new passkey, or the id of the one to remove. */
	let asks = $state<'add' | (string & {})>('');
	let busy = $state(false);
	let problem = $state('');

	const date = (time: number) =>
		new Date(time * 1000).toLocaleDateString(settings.language, { day: 'numeric', month: 'long', year: 'numeric' });

	async function run(work: () => Promise<void>) {
		busy = true;
		problem = '';
		try {
			await work();
			asks = '';
			code = '';
		} catch (error) {
			problem = explain(error);
		}
		busy = false;
	}

	function explain(error: unknown): string {
		if (error instanceof DOMException) return t().finger.canceled;
		const { message } = error as Error;
		if (message === 'many') return t().login.many;
		return message === 'confirm' ? t().login.wrong : `${t().refused} ${message}`;
	}
</script>

<section class="panel">
	<h2>{t().finger.title}</h2>
	<p>{t().finger.about}</p>
	{#if !now.passkeys || !supported()}
		<p class="muted">{t().finger.needsName}</p>
	{:else}
		{#if now.passkeys.length > 0}
			<ul>
				{#each now.passkeys as { id, name, added } (id)}
					<li>
						<span><strong>{name}</strong> <span class="muted">{t().finger.since(date(added))}</span></span>
						<button class="button quiet" disabled={busy} onclick={() => (asks = id)}>
							{t().finger.remove}
						</button>
					</li>
				{/each}
			</ul>
		{:else}
			<p class="muted">{t().finger.none}</p>
		{/if}
		{#if asks}
			<form
				onsubmit={(event) => {
					event.preventDefault();
					void run(() => (asks === 'add' ? node.addPasskey(code) : node.removePasskey(asks, code)));
				}}
			>
				<label for="again">{t().login.code}</label>
				<input id="again" class="field" type="password" autocomplete="current-password" bind:value={code} />
				<div>
					<button class="button" disabled={busy || !code.trim()}>
						{asks === 'add' ? t().finger.add : t().finger.remove}
					</button>
					{#if asks !== 'add'}
						<button type="button" class="button quiet" disabled={busy} onclick={() => run(() => node.removePasskey(asks, ''))}>
							<Icon name="fingerprint" />{t().finger.remove}
						</button>
					{/if}
					<button type="button" class="button quiet" onclick={() => (asks = '')}>{t().cancel}</button>
				</div>
			</form>
		{:else}
			<button class={['button', { quiet: now.passkeys.length > 0 }]} onclick={() => (asks = 'add')}>{t().finger.add}</button>
		{/if}
	{/if}
	{#if problem}<p class="bad" role="alert">{problem}</p>{/if}
</section>

<style>
	section,
	form {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 12px;
	}

	ul {
		width: 100%;
	}

	li {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		padding: 6px 0;
	}

	form {
		width: 100%;
		max-width: 420px;
	}

	div {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
	}

	label {
		font-weight: 650;
	}
</style>
