<script lang="ts">
	/** Only on paper: a slip with a QR code for everybody. */
	import { linkOf, type Claim } from '#lib/kit/proofLink.ts';
	import ProofCode from './ProofCode.svelte';
	import { publicPage } from './publicPage.ts';

	let { claims, names }: { claims: Claim[]; names: string[] } = $props();
</script>

<div class="sheet">
	{#each claims as claim, i (claim.secret)}
		<section>
			<h2><bdi>{names[i]}</bdi></h2>
			<ProofCode link={linkOf(claim, publicPage())} caption={claim.topic} />
			<p class="mono">{linkOf(claim, publicPage())}</p>
		</section>
	{/each}
</div>

<style>
	.sheet {
		display: none;
	}

	@media print {
		:global(body *) {
			visibility: hidden;
		}

		.sheet,
		.sheet :global(*) {
			visibility: visible;
		}

		.sheet {
			position: absolute;
			top: 0;
			left: 0;
			display: block;
			width: 100%;
			background: #fff;
			color: #000;
		}

		section {
			padding: 16px;
			border-bottom: 1px dashed #000;
			text-align: center;
			break-inside: avoid;
		}

		.mono {
			font-size: 8px;
			overflow-wrap: anywhere;
		}
	}
</style>
