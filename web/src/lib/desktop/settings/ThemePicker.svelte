<script lang="ts">
	import { t } from '#lib/i18n/index.svelte.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import { pick } from '../texts/index.ts';
	import * as texts from '../texts/settings.ts';

	const text = $derived(pick(texts));
	const id = $props.id();
	const { stored } = $derived(settings);
	const chosen = $derived(stored.theme === 'dark' ? stored.night : stored.theme);
	const looks = $derived([
		{ value: 'black', label: t().settings.dark },
		{ value: 'dim', label: t().settings.dim },
		{ value: 'light', label: t().settings.light },
		{ value: 'system', label: t().settings.system }
	] as const);
</script>

<!-- The colors of app.css, because every picture shows another theme than the page -->
{#snippet picture(look: 'black' | 'dim' | 'light')}
	<span class={['picture', look]}>
		<span class="side"></span>
		<span class="content">
			<span class="text"></span>
			<span class="text short"></span>
			<span class="fill"></span>
		</span>
	</span>
{/snippet}

<fieldset>
	<legend class="label">{t().settings.theme}</legend>
	<div class="looks">
		{#each looks as { value, label } (value)}
			<label>
				<input
					type="radio"
					name={id}
					checked={value === chosen}
					onchange={() => settings.setLook(value)}
				/>
				<span class="pictures" aria-hidden="true">
					{#if value === 'system'}
						{@render picture(stored.night)}
						<span class="half">{@render picture('light')}</span>
					{:else}
						{@render picture(value)}
					{/if}
				</span>
				<b>{label}</b>
				<span class="muted small">{text.themes[value]}</span>
			</label>
		{/each}
	</div>
</fieldset>

<style>
	fieldset {
		margin: 0;
		padding: 0;
		border: 0;
	}

	legend {
		padding: 0;
	}

	.looks {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(112px, 1fr));
		gap: 14px;
	}

	label {
		position: relative;
		display: block;
		cursor: pointer;
	}

	/* The picture shows what is chosen */
	input {
		position: absolute;
		opacity: 0;
	}

	b,
	label > .small {
		display: block;
	}

	b {
		font-weight: 600;
	}

	.pictures {
		position: relative;
		display: block;
		height: 88px;
		margin-bottom: 8px;
		overflow: hidden;
		border-radius: 10px;
		outline: 1px solid var(--line);
	}

	label:hover .pictures {
		outline-color: var(--edge);
	}

	input:checked + .pictures {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}

	input:focus-visible + .pictures {
		outline: 2px solid var(--text);
		outline-offset: 4px;
	}

	.half {
		position: absolute;
		inset: 0;
		clip-path: polygon(100% 0, 100% 100%, 0 100%);
	}

	.picture {
		display: flex;
		height: 100%;
		background: var(--one);
	}

	.side {
		width: 24%;
		border-right: 1px solid var(--three);
		background: var(--two);
	}

	.content {
		flex: 1;
		display: flex;
		flex-direction: column;
		gap: 7px;
		margin: 12px 10px;
		padding: 10px;
		border-radius: 6px;
		background: var(--two);
	}

	.text {
		height: 5px;
		border-radius: 3px;
		background: var(--four);
	}

	.short {
		width: 60%;
		opacity: 0.5;
	}

	.fill {
		width: 34px;
		height: 12px;
		margin-top: auto;
		border-radius: 4px;
		background: var(--five);
	}

	.black {
		--one: #000000;
		--two: #0c0c0f;
		--three: #202026;
		--four: #f7f7f8;
		--five: #2ee6c5;
	}

	.dim {
		--one: #0b1020;
		--two: #141b31;
		--three: #27314f;
		--four: #e8ecf8;
		--five: #2ee6c5;
	}

	.light {
		--one: #f3f5fb;
		--two: #ffffff;
		--three: #dde2ef;
		--four: #0b1020;
		--five: #0a7a68;
	}
</style>
