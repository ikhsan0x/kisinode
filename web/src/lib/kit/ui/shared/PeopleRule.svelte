<script lang="ts" module>
	export interface Member {
		address: string;
		/** The name that was typed for the address. */
		name?: string;
	}
</script>

<script lang="ts">
	/** Who belongs to a shared wallet, and how many of them have to agree. */
	import { app } from '#lib/app.svelte.ts';
	import { pick } from '#lib/desktop/texts/index.ts';
	import { nameOf } from '#lib/format.ts';
	import { MOST_OWNERS, riskOf } from '#lib/kit/shared.ts';
	import * as common from '#lib/kit/texts/common.ts';
	import { fill } from '#lib/kit/texts/fill.ts';
	import * as texts from '#lib/kit/texts/shared.ts';
	import Choice from '#lib/ui/Choice.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Note from '#lib/ui/Note.svelte';
	import Person from '../Person.svelte';
	import PersonField from '../PersonField.svelte';
	import Section from '../Section.svelte';
	import Tag from '../Tag.svelte';
	import Warning from '../Warning.svelte';

	interface Props {
		people: Member[];
		threshold: number;
		/** Whether this can be reviewed: enough people, and every risk is accepted. */
		ok: boolean;
		/** Who belongs to it now. Nobody for a new one. */
		before?: string[];
		/** Cannot be removed. */
		fixed?: string;
		/** Address of the wallet itself, if there is one. */
		wallet?: string;
	}

	let {
		people = $bindable(),
		threshold = $bindable(),
		ok = $bindable(),
		before = [],
		fixed,
		wallet
	}: Props = $props();

	/** More than these do not fit next to each other. */
	const MOST_BUTTONS = 5;
	const text = $derived(pick(texts));
	const total = $derived(people.length);
	const risk = $derived(total > 1 ? riskOf(total, threshold) : null);
	/** More than half, so that two groups can never decide different things. */
	const usual = (count: number) => Math.floor(count / 2) + 1;
	/** With two people, every rule is risky. */
	const better = $derived<[number, number]>([usual(Math.max(3, total)), Math.max(3, total)]);
	const everybody = $derived(risk === 'nobody-may-be-missing');
	const options = $derived(
		people.map((_, i) => ({ value: String(i + 1), label: fill(text.list.ruleShort, i + 1, total) }))
	);
	const leaving = $derived(before.filter((address) => !people.some((one) => one.address === address)));

	let agreed = $state(false);
	$effect(() => {
		ok = total > 1 && (!risk || agreed);
	});

	function change(next: Member[]) {
		people = next;
		choose(usual(next.length));
	}

	function choose(count: number) {
		threshold = count;
		agreed = false;
	}

	function add({ address, name }: Member): string | undefined {
		const called = address === app.address ? pick(common).name.mine : (name ?? nameOf(address));
		if (people.some((one) => one.address === address)) return fill(text.list.twice, called);
		if (address === wallet) return text.people.itself;
		if (people.length >= MOST_OWNERS) return fill(text.people.tooMany, MOST_OWNERS);
		change([...people, { address, name }]);
	}
</script>

<div class="stack" role="group" aria-label={text.list.people}>
	<Section title={text.list.people} rows>
		{#each people as { address, name } (address)}
			{#snippet end()}
				{#if before.length > 0 && !before.includes(address)}<Tag kind="good" text={text.people.joins} />{/if}
				{#if address !== fixed}
					<button
						class="icon-button"
						type="button"
						aria-label={fill(text.people.remove, name ?? nameOf(address))}
						onclick={() => change(people.filter((one) => one.address !== address))}
					>
						<Icon name="close" size={18} />
					</button>
				{/if}
			{/snippet}
			<Person {address} note={name && name !== nameOf(address) ? name : undefined} {end} />
		{/each}
		{#each leaving as address (address)}
			{#snippet end()}<Tag kind="bad" text={text.people.leaves} />{/snippet}
			<Person {address} {end} />
		{/each}
	</Section>
	<PersonField
		label={text.list.addPerson}
		onadd={add}
		without={[...people.map(({ address }) => address), ...(wallet ? [wallet] : [])]}
	/>
	{#if total < 2}
		<Note>{text.list.fewer}</Note>
	{:else}
		<div>
			<p class="label">{text.list.howMany}</p>
			{#if total <= MOST_BUTTONS}
				<Choice
					label={text.list.howMany}
					{options}
					value={String(threshold)}
					onchange={(value) => choose(Number(value))}
				/>
			{:else}
				<select
					class="field"
					aria-label={text.list.howMany}
					value={String(threshold)}
					onchange={(event) => choose(Number(event.currentTarget.value))}
				>
					{#each options as { value, label } (value)}<option {value}>{label}</option>{/each}
				</select>
			{/if}
		</div>
		{#if risk}
			<Warning
				title={everybody ? text.list.allTitle : text.list.oneTitle}
				agree={text.list.allCheck}
				bind:agreed
			>
				<p>{everybody ? fill(text.list.allText, ...better) : fill(text.list.oneText, total)}</p>
				{#if total > 2}
					<button class="use" type="button" onclick={() => choose(better[0])}>
						{fill(text.list.useThis, ...better)}
					</button>
				{/if}
			</Warning>
		{:else}
			<Note icon="shield">{fill(text.list.good, threshold, total)}</Note>
		{/if}
	{/if}
</div>

<style>
	.use {
		justify-self: start;
		min-height: 44px;
		padding: 0 14px;
		border-radius: 10px;
		background: var(--cell);
		font-weight: 600;
	}
</style>
