<script lang="ts">
	import { node } from './api.svelte';
	import Icon from './Icon.svelte';
	import { supported } from './passkey';
	import { t } from './texts.svelte';
	import type { Proof } from './types';

	let code = $state('');
	let busy = $state(false);
	let wrong = $state('');

	async function open(proof: () => Promise<Proof>, refused: string) {
		busy = true;
		wrong = '';
		try {
			const result = await node.login(await proof());
			if (result !== true) wrong = result === 'wrong' ? refused : t().login[result];
		} catch (error) {
			wrong = (error as Error).message === 'many' ? t().login.many : t().finger.canceled;
		}
		busy = false;
	}

	function submit(event: SubmitEvent) {
		event.preventDefault();
		void open(async () => ({ code }), t().login.wrong);
	}
</script>

<form onsubmit={submit}>
	<h1>{t().login.title}</h1>
	<p>{t().login.text}</p>
	<label for="code">{t().login.code}</label>
	<input
		id="code"
		class="field"
		type="password"
		autocomplete="current-password"
		autocapitalize="off"
		spellcheck="false"
		aria-describedby="wrong"
		bind:value={code}
	/>
	<p id="wrong" class="bad" role="alert">{wrong}</p>
	<button class="button" disabled={busy || !code.trim()}>{t().login.open}</button>
	{#if supported()}
		<button
			type="button"
			class="button quiet"
			disabled={busy}
			onclick={() => open(() => node.finger({ for: 'login' }), t().finger.wrong)}
		>
			<Icon name="fingerprint" />{t().finger.login}
		</button>
	{/if}
	<p class="muted small">{t().login.forgot}<br /><code>curl -fsSL https://kisinode.kevincode.space/install.sh | sudo sh -s -- code</code></p>
</form>

<style>
	form {
		display: flex;
		flex-direction: column;
		gap: 12px;
		max-width: 420px;
		margin: 0 auto;
		padding: 12vh 20px 40px;
	}

	h1 {
		font-size: 32px;
		line-height: 1.15;
	}

	label {
		margin-top: 12px;
		font-weight: 650;
	}

	#wrong:empty {
		display: none;
	}

	form > :last-child {
		margin-top: 20px;
	}

	code {
		display: block;
		margin-top: 6px;
		overflow-wrap: anywhere;
		color: var(--text);
	}
</style>
