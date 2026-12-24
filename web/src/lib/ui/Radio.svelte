<script lang="ts" generics="T extends string">
	interface Props {
		title: string;
		options: { value: T; label: string; note?: string }[];
		value: T;
		onchange: (value: T) => void;
	}

	let { title, options, value, onchange }: Props = $props();
</script>

<fieldset>
	<legend>{title}</legend>
	<div class="rows">
		{#each options as option (option.value)}
			<label>
				<span>
					{option.label}
					{#if option.note}<span class="small muted note">{option.note}</span>{/if}
				</span>
				<input
					type="radio"
					name={title}
					checked={option.value === value}
					onchange={() => onchange(option.value)}
				/>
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
		padding: 5px 0;
		color: var(--muted);
		font-size: 14px;
		font-weight: 600;
	}

	.rows {
		padding: 0 14px;
		border-radius: 12px;
		background: var(--panel);
	}

	label {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		min-height: 54px;
		font-weight: 500;
		cursor: pointer;
	}

	label + label {
		border-top: 1px solid var(--line);
	}

	.note {
		display: block;
		font-weight: 400;
	}

	input {
		width: 22px;
		height: 22px;
		margin: 0;
		accent-color: var(--accent);
	}
</style>
