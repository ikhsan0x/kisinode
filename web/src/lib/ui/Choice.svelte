<script lang="ts" generics="T extends string">
	interface Props {
		label: string;
		options: { value: T; label: string }[];
		value: T;
		onchange: (value: T) => void;
	}

	let { label, options, value, onchange }: Props = $props();
</script>

<div role="group" aria-label={label}>
	{#each options as option (option.value)}
		<button
			type="button"
			aria-pressed={option.value === value}
			onclick={() => onchange(option.value)}>{option.label}</button
		>
	{/each}
</div>

<style>
	div {
		display: flex;
		gap: 2px;
		padding: 3px;
		border-radius: 11px;
		background: var(--cell);
	}

	button {
		flex: 1;
		min-height: 38px;
		border-radius: 8px;
		font-size: 14px;
		font-weight: 600;
	}

	[aria-pressed='true'] {
		background: var(--fill);
		color: var(--on-fill);
	}
</style>
