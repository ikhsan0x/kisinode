<script lang="ts" module>
	import type { Hex } from 'viem';

	export interface Fingerprinted {
		name: string;
		size: number;
		print: Hex;
	}
</script>

<script lang="ts">
	/** Takes a file, and calculates its fingerprint on this device. */
	import { pick } from '#lib/desktop/texts/index.ts';
	import { fileDigest } from '#lib/kit/proofs.ts';
	import * as texts from '#lib/kit/texts/proofs.ts';
	import { settings } from '#lib/settings.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import { isDesktop } from '#lib/view.ts';

	interface Props {
		chosen?: Fingerprinted;
		/** Only a button, without the big area. */
		small?: boolean;
	}

	let { chosen = $bindable(), small = false }: Props = $props();

	const text = $derived(pick(texts).check);
	let input: HTMLInputElement;
	let name = $state('');
	let done = $state<number>();
	let failed = $state(false);
	let reading: AbortController | undefined;

	const size = (bytes: number) => {
		const [value, unit] = bytes < 1e6 ? [bytes / 1e3, 'KB'] : [bytes / 1e6, 'MB'];
		return `${value.toLocaleString(settings.language, { maximumFractionDigits: 1 })} ${unit}`;
	};

	async function take(file: File | undefined) {
		if (!file) return;
		reading?.abort();
		const { signal } = (reading = new AbortController());
		name = file.name;
		done = 0;
		failed = false;
		chosen = undefined;
		try {
			const print = await fileDigest(file, (part) => (done = part), signal);
			chosen = { name: file.name, size: file.size, print };
			done = undefined;
		} catch {
			if (signal.aborted) return;
			failed = true;
			done = undefined;
		}
	}

	function drop(event: DragEvent) {
		// Or the browser would open it
		event.preventDefault();
		void take(event.dataTransfer?.files[0]);
	}

	$effect(() => () => reading?.abort());
</script>

<input
	bind:this={input}
	type="file"
	hidden
	onchange={() => {
		void take(input.files?.[0]);
		input.value = '';
	}}
/>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div ondragover={(event) => event.preventDefault()} ondrop={drop}>
	{#if done !== undefined}
		<div class="card stack" role="status">
			<p class="line"><Icon name="file" /><span class="name"><bdi>{name}</bdi></span></p>
			<p class="small muted">{text.hashing}</p>
			<progress value={done} aria-label={text.hashing}></progress>
		</div>
	{:else if chosen}
		<div class="card stack">
			<p class="line">
				<Icon name="file" />
				<span class="name"><bdi>{chosen.name}</bdi><span class="small muted">{size(chosen.size)}</span></span>
				<button class="other" type="button" onclick={() => input.click()}>{text.otherFile}</button>
			</p>
			<p class="small muted">{text.print}</p>
			<p class="mono print" data-testid="print">{chosen.print.slice(2)}</p>
		</div>
	{:else if small}
		<button class="button quiet" type="button" onclick={() => input.click()}>
			<Icon name="file" />{text.drop}
		</button>
	{:else}
		<button class="drop" type="button" onclick={() => input.click()}>
			<Icon name="file" size={28} />{isDesktop() ? text.dropWide : text.drop}
			<span class="small muted">{text.local}</span>
		</button>
	{/if}
	{#if failed}<p class="small error" role="alert">{text.errFile}</p>{/if}
</div>

<style>
	.line {
		display: flex;
		align-items: center;
		gap: 12px;
	}

	.name {
		flex: 1;
		min-width: 0;
		overflow-wrap: anywhere;
		font-weight: 500;
	}

	.name .small {
		display: block;
		font-weight: 400;
	}

	.other {
		min-height: 44px;
		color: var(--accent);
		font-weight: 500;
	}

	.print {
		margin-top: -8px;
		overflow-wrap: anywhere;
	}

	progress {
		width: 100%;
		accent-color: var(--accent);
	}

	.drop {
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 8px;
		width: 100%;
		min-height: 132px;
		padding: 16px;
		border: 1.5px dashed var(--edge);
		border-radius: 12px;
		background: var(--panel);
		font-weight: 600;
		text-align: center;
	}

	.drop span {
		font-weight: 400;
	}
</style>
