<script lang="ts">
	/** The link of a proof as a QR code. Nothing if the link is too long for one. */
	import { encode } from 'uqr';
	import { pick } from '#lib/desktop/texts/index.ts';
	import * as texts from '#lib/kit/texts/proofs.ts';

	let { link, caption }: { link: string; caption: string } = $props();

	const text = $derived(pick(texts).one);
	const code = $derived.by(() => {
		try {
			const { data, size } = encode(link, { ecc: 'M', border: 0 });
			const path = data.flatMap((row, y) => row.map((dark, x) => (dark ? `M${x} ${y}h1v1h-1z` : ''))).join('');
			return { size, path };
		} catch {
			return undefined;
		}
	});
</script>

{#if code}
	<figure>
		<svg viewBox="0 0 {code.size} {code.size}" role="img" aria-label={text.qr}><path d={code.path} /></svg>
		<figcaption dir="auto">{caption}</figcaption>
	</figure>
{:else}
	<p class="small muted">{text.tooLong}</p>
{/if}

<style>
	/* Always dark on light, because many cameras cannot read the opposite */
	figure {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 14px;
		margin: 0;
		padding: 20px 16px;
		border-radius: 16px;
		background: #fff;
		color: #0b1020;
	}

	svg {
		width: 216px;
		max-width: 100%;
		height: auto;
		aspect-ratio: 1;
		shape-rendering: crispEdges;
	}

	figcaption {
		max-width: 100%;
		font-weight: 700;
		text-align: center;
		overflow-wrap: anywhere;
	}
</style>
