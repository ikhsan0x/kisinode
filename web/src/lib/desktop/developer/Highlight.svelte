<script lang="ts">
	/** Colors JSON and small pieces of JavaScript. Everything stays text, because it comes
	 * from strangers. */
	let { code }: { code: string } = $props();

	/** Longer texts would need a new element for thousands of words. */
	const MOST = 60_000;
	const WORDS =
		/(?<note>\/\/[^\n]*)|(?<text>"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*')(?<colon>\s*:)?|(?<word>\b(?:import|from(?=\s+')|const|await|async|new|true|false|null)\b)/g;

	const parts = $derived.by(() => {
		if (code.length > MOST) return [{ text: code, kind: '' }];
		const parts: { text: string; kind: string }[] = [];
		let end = 0;
		for (const { 0: whole, index, groups } of code.matchAll(WORDS)) {
			const { note, text, colon, word } = groups!;
			parts.push({ text: code.slice(end, index), kind: '' });
			parts.push({ text: note ?? text ?? word, kind: note ? 'note' : text && !colon ? 'text' : 'word' });
			if (colon) parts.push({ text: colon, kind: '' });
			end = index + whole.length;
		}
		return [...parts, { text: code.slice(end), kind: '' }];
	});
</script>

{#each parts as { text, kind }, i (i)}{#if kind}<span class={kind}>{text}</span>{:else}{text}{/if}{/each}

<style>
	.word {
		color: var(--mine);
	}

	.text {
		color: var(--accent);
	}

	.note {
		color: var(--muted);
	}
</style>
