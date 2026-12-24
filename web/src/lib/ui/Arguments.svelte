<script lang="ts">
	import type { AbiParameter } from '#lib/abi.ts';
	import { t } from '#lib/i18n/index.svelte.ts';

	interface Props {
		params: readonly AbiParameter[];
		/** What the user typed for each of them. */
		texts: string[];
	}

	let { params, texts = $bindable() }: Props = $props();
	const id = $props.id();

	function example(type: string): string {
		if (type.endsWith(']')) return '["…", "…"]';
		if (type === 'tuple') return '{"…": "…"}';
		if (type === 'address') return t().contracts.addressPlaceholder;
		if (/^bytes/.test(type)) return '0x…';
		return '';
	}
</script>

{#each params as param, i (i)}
	<div>
		<label class="label" for="{id}-{i}">
			{param.name?.replace(/_$/, '') || t().contracts.argument(i + 1)}
			<span class="mono type">{param.type}</span>
		</label>
		{#if param.type === 'bool'}
			<select id="{id}-{i}" class="field" bind:value={texts[i]} required>
				<option value="true">true</option>
				<option value="false">false</option>
			</select>
		{:else}
			<input
				id="{id}-{i}"
				class="field"
				autocomplete="off"
				autocapitalize="off"
				spellcheck="false"
				inputmode={/^uint\d*$/.test(param.type) ? 'numeric' : undefined}
				placeholder={example(param.type)}
				required={param.type !== 'string'}
				bind:value={texts[i]}
			/>
		{/if}
	</div>
{/each}

<style>
	.type {
		margin-left: 4px;
		font-size: 12px;
		font-weight: 400;
	}
</style>
