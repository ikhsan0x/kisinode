<script lang="ts">
	/** A labelled input, with what is wrong with it right below. */
	import type { HTMLInputAttributes } from 'svelte/elements';

	interface Props extends Omit<HTMLInputAttributes, 'value'> {
		label: string;
		value: string;
		hint?: string;
		error?: string;
		mono?: boolean;
		/** Makes it a text of several lines. */
		lines?: number;
	}

	let { label, value = $bindable(), hint, error, mono = false, lines, ...input }: Props = $props();

	const uid = $props.id();
	/** Empty fields are no mistake before somebody has left them. */
	let left = $state(false);
	const shown = $derived(value.trim() || left ? error : undefined);
</script>

<div>
	<label class="label" for={uid}>{label}</label>
	{#if lines}
		<textarea
			id={uid}
			class={['field', { mono }]}
			rows={lines}
			wrap="off"
			spellcheck="false"
			placeholder={input.placeholder}
			aria-invalid={!!shown}
			aria-describedby="{uid}-note"
			bind:value
			onblur={() => (left = true)}
		></textarea>
	{:else}
		<input
			{...input}
			id={uid}
			class={['field', { mono }]}
			autocomplete="off"
			spellcheck="false"
			aria-invalid={!!shown}
			aria-describedby="{uid}-note"
			bind:value
			onblur={() => (left = true)}
		/>
	{/if}
	<p id="{uid}-note" class={['note small', shown ? 'error' : 'muted']} role={shown ? 'alert' : undefined}>
		{shown ?? hint ?? ''}
	</p>
</div>

<style>
	textarea {
		display: block;
		width: 100%;
		padding-block: 11px;
		resize: vertical;
	}

	[aria-invalid='true'] {
		border-color: var(--red);
	}

	.note:not(:empty) {
		margin-top: 6px;
	}
</style>
