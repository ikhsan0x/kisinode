<script lang="ts">
	import { node } from './api.svelte';
	import Command from './Command.svelte';
	import Fingerprint from './Fingerprint.svelte';
	import { LANGUAGES, settings, t, type Language } from './texts.svelte';
	import type { State } from './types';

	let { state }: { state: State } = $props();

	const id = $derived(settings.language === 'id' ? '/id' : '');
	const themes = $derived([
		['black', t().settings.black],
		['dim', t().settings.dim],
		['light', t().settings.light],
		['system', t().settings.system]
	] as const);
</script>

<div class="columns">
	<section class="panel">
		<fieldset>
			<legend>{t().language}</legend>
			{#each Object.entries(LANGUAGES) as [code, name] (code)}
				<label>
					<input
						type="radio"
						name="language"
						checked={settings.language === code}
						onchange={() => settings.set({ language: code as Language })}
					/>{name}
				</label>
			{/each}
		</fieldset>
		<fieldset>
			<legend>{t().theme}</legend>
			{#each themes as [theme, name] (theme)}
				<label>
					<input type="radio" name="theme" checked={settings.theme === theme} onchange={() => settings.set({ theme })} />{name}
				</label>
			{/each}
		</fieldset>
	</section>
	<section class="panel">
		<h2>{t().settings.help}</h2>
		<ul>
			<li><a href="https://kisinode.kevincode.space{id}/run-validator" target="_blank" rel="noreferrer">{t().settings.guide}</a></li>
			{#if state.wallet}
				<li><a href="https://kisiscan.kevincode.space/address/{state.wallet.address}" target="_blank" rel="noreferrer">{t().settings.scan}</a></li>
			{/if}
			<li><a href="https://github.com/ikhsan0x/kisinode/tree/v{state.version}" target="_blank" rel="noreferrer">{t().settings.source}</a></li>
		</ul>
	</section>
</div>
<Fingerprint {state} />
<section class="panel code">
	<h2>{t().login.code}</h2>
	<p>{t().settings.codeText}</p>
	<Command text="curl -fsSL https://kisinode.kevincode.space/install.sh | sudo sh -s -- code" />
	<button class="button quiet" onclick={() => node.logout()}>{t().logout}</button>
</section>

<style>
	fieldset {
		display: flex;
		flex-wrap: wrap;
		gap: 0 24px;
		margin: 0;
		padding: 0;
		border: 0;
	}

	fieldset + fieldset {
		margin-top: 18px;
	}

	legend {
		padding: 0;
		font-size: 18px;
		font-weight: 650;
	}

	label {
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 44px;
		cursor: pointer;
	}

	input {
		width: 20px;
		height: 20px;
		accent-color: var(--fill);
	}

	li a {
		display: inline-block;
		padding: 10px 0;
	}

	.code {
		display: flex;
		flex-direction: column;
		align-items: stretch;
		gap: 12px;
	}

	.button {
		align-self: flex-start;
	}
</style>
