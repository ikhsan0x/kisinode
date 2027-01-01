<script lang="ts">
	import { pick } from '#lib/desktop/texts/index.ts';
	import type { Verdict } from '#lib/kit/proofs.ts';
	import * as texts from '#lib/kit/texts/proofs.ts';
	import Tag from '../Tag.svelte';

	let { state }: { state: Verdict['state'] } = $props();

	const text = $derived(pick(texts).list);
	const tags = $derived({
		counts: { text: text.counts, kind: 'good' as const },
		ended: { text: text.ended, kind: undefined },
		revoked: { text: text.taken, kind: 'bad' as const },
		unknown: { text: text.notSeen, kind: undefined }
	});
</script>

<Tag {...tags[state]} />
