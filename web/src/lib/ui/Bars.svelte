<script lang="ts">
	interface Props {
		title: string;
		/** Oldest first. */
		values: number[];
		/** Names the bar with this index, for example with a time. */
		name: (index: number) => string;
		/** The value of one bar in words. */
		describe: (value: number) => string;
		/** Shown while no bar is selected. */
		summary: string;
		/** Below the bars, from left to right. Otherwise the names of the first and the last. */
		axis?: string[];
		/** For computers: a panel that is as high as the ones next to it. */
		wide?: boolean;
		/** See `Panel`. */
		flex?: string;
	}

	let { title, values, name, describe, summary, axis, wide = false, flex }: Props = $props();

	let selected = $state<number>();
	const highest = $derived(Math.max(1, ...values));
	const last = $derived(values.length - 1);

	function move(event: KeyboardEvent) {
		const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
		if (!step) return;
		event.preventDefault();
		selected = Math.min(last, Math.max(0, (selected ?? last + 1) + step));
	}
</script>

<section class={wide ? 'panel wide' : 'card'} style:flex>
	<div class="head">
		<h2>{title}</h2>
		<output class="small numeric">
			{#if selected === undefined}
				<span class="muted">{summary}</span>
			{:else}
				<b>{describe(values[selected])}</b> <span class="muted">{name(selected)}</span>
			{/if}
		</output>
	</div>
	<!-- The table below has the same numbers for screen readers -->
	<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
	<div
		class="plot"
		role="img"
		aria-label={title}
		tabindex="0"
		onkeydown={move}
		onblur={() => (selected = undefined)}
		onpointerleave={() => (selected = undefined)}
	>
		<span class="limit small muted numeric">{highest}</span>
		{#each values as value, i (i)}
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<span
				class={['column', { selected: i === selected }]}
				onpointerenter={() => (selected = i)}
				onpointerdown={() => (selected = i)}
			>
				{#if value > 0}<span class="bar" style:height="{(value / highest) * 100}%"></span>{/if}
			</span>
		{/each}
	</div>
	<div class="axis small muted numeric" aria-hidden="true">
		{#each axis ?? [name(0), name(last)] as text (text)}<span>{text}</span>{/each}
	</div>
	<div class="hidden">
		<table>
			<caption>{title}</caption>
			<tbody>
				{#each values as value, i (i)}
					<tr><th scope="row">{name(i)}</th><td>{describe(value)}</td></tr>
				{/each}
			</tbody>
		</table>
	</div>
</section>

<style>
	section {
		position: relative;
	}

	.head,
	.axis {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 12px;
	}

	h2 {
		font-size: 15px;
		font-weight: 600;
	}

	b {
		font-weight: 600;
	}

	.plot {
		position: relative;
		display: flex;
		height: 108px;
		margin: 10px 0 4px;
		padding-top: 18px;
		border-bottom: 1px solid var(--line);
	}

	/* Hairline at the highest value */
	.plot::before {
		content: '';
		position: absolute;
		top: 18px;
		right: 0;
		left: 0;
		border-top: 1px solid var(--line);
	}

	.limit {
		position: absolute;
		top: 0;
		left: 0;
		line-height: 16px;
	}

	/* The whole column reacts, not only the bar */
	.column {
		flex: 1;
		display: flex;
		align-items: flex-end;
		justify-content: center;
		padding: 0 1px;
	}

	.selected {
		background: var(--cell);
	}

	.bar {
		position: relative;
		width: 100%;
		max-width: 24px;
		min-height: 3px;
		border-radius: 4px 4px 0 0;
		background: var(--bar);
	}

	.wide {
		display: flex;
		flex-direction: column;
	}

	.wide h2 {
		font-size: 16px;
		white-space: nowrap;
	}

	.wide output {
		text-align: right;
	}

	.wide .plot {
		flex: 1;
		min-height: 150px;
	}

	.wide .column {
		padding: 0 2px;
	}

	/* Only for screen readers. Tables ignore a height, so it is around one */
	.hidden {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
	}
</style>
